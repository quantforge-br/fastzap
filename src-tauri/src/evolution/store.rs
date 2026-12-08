//! Local copy of an Evolution Go account's chats (SQLite in the account's
//! `evolution` directory). The server keeps no browsable history, so this is
//! the only place older messages can be read from.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

use super::client::{ArchivedChat, Contact};
use super::model::{
    Change, Details, Event, History, Message, MessageButton, MessageKind, PollVote, Receipt,
    Status, audio_info, bare_jid, context_of_raw, details, is_lid, is_phone, media_message,
    option_hash, quote_of_raw, shown,
};

pub type StoreResult<T> = Result<T, rusqlite::Error>;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS chats (
    jid TEXT PRIMARY KEY,
    name TEXT NOT NULL DEFAULT '',
    ts INTEGER NOT NULL DEFAULT 0,
    unread INTEGER NOT NULL DEFAULT 0,
    preview TEXT NOT NULL DEFAULT '',
    preview_kind TEXT NOT NULL DEFAULT 'text',
    preview_from_me INTEGER NOT NULL DEFAULT 0,
    archived INTEGER NOT NULL DEFAULT 0,
    preview_seconds INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS messages (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    chat TEXT NOT NULL,
    id TEXT NOT NULL,
    sender TEXT NOT NULL DEFAULT '',
    from_me INTEGER NOT NULL DEFAULT 0,
    ts INTEGER NOT NULL DEFAULT 0,
    kind TEXT NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    file_name TEXT NOT NULL DEFAULT '',
    mime TEXT NOT NULL DEFAULT '',
    push_name TEXT NOT NULL DEFAULT '',
    quote_id TEXT NOT NULL DEFAULT '',
    quote_participant TEXT NOT NULL DEFAULT '',
    quote_text TEXT NOT NULL DEFAULT '',
    quote_kind TEXT NOT NULL DEFAULT 'text',
    status INTEGER NOT NULL DEFAULT 3,
    edited INTEGER NOT NULL DEFAULT 0,
    revoked INTEGER NOT NULL DEFAULT 0,
    raw TEXT NOT NULL DEFAULT 'null',
    media_file TEXT NOT NULL DEFAULT '',
    -- JSON list of `MessageButton`.
    buttons TEXT NOT NULL DEFAULT '[]',
    -- Audio: duration, WhatsApp waveform bytes and the voice message flag.
    seconds INTEGER NOT NULL DEFAULT 0,
    waveform BLOB NOT NULL DEFAULT x'',
    voice INTEGER NOT NULL DEFAULT 0,
    -- Forwarding score: 0 when the message was not forwarded.
    forwarded INTEGER NOT NULL DEFAULT 0,
    -- JSON list of the JIDs the text mentions.
    mentions TEXT NOT NULL DEFAULT '[]',
    UNIQUE (chat, id)
);
CREATE INDEX IF NOT EXISTS messages_by_time ON messages (chat, ts, seq);
-- The chat list reads the status of our newest message per chat.
CREATE INDEX IF NOT EXISTS own_messages_by_time ON messages (chat, from_me, ts, seq);
-- Echoes and receipts that name an unknown chat are matched by message id.
CREATE INDEX IF NOT EXISTS messages_by_id ON messages (id);
CREATE TABLE IF NOT EXISTS reactions (
    chat TEXT NOT NULL,
    target TEXT NOT NULL,
    sender TEXT NOT NULL,
    emoji TEXT NOT NULL,
    PRIMARY KEY (chat, target, sender)
);
-- The newest vote of each voter in a poll; `voter` is empty for our own and
-- `options` is a JSON list of option hashes (see `model::option_hash`).
CREATE TABLE IF NOT EXISTS poll_votes (
    chat TEXT NOT NULL,
    poll TEXT NOT NULL,
    voter TEXT NOT NULL,
    options TEXT NOT NULL DEFAULT '[]',
    ts INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (chat, poll, voter)
);
CREATE TABLE IF NOT EXISTS contacts (
    jid TEXT PRIMARY KEY,
    name TEXT NOT NULL DEFAULT '',
    push_name TEXT NOT NULL DEFAULT ''
);
-- The phone names a one-to-one chat by its LID or its phone JID; chats,
-- senders and receipts are stored under the phone JID once it is known.
CREATE TABLE IF NOT EXISTS lid_map (
    lid TEXT PRIMARY KEY,
    pn TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

/// Meta key holding the linked phone number (see `ChatStore::bind`).
pub const BIND_OWNER: &str = "bind:owner";

/// Journal position of `GET /chat/events`.
const CURSOR: &str = "journal_cursor";

fn status_rank(status: Status) -> i64 {
    match status {
        Status::Pending => 0,
        Status::Unknown => 1,
        Status::Failed => 2,
        Status::Sent => 3,
        Status::Delivered => 4,
        Status::Read => 5,
    }
}

fn rank_status(rank: i64) -> Status {
    match rank {
        0 => Status::Pending,
        1 => Status::Unknown,
        2 => Status::Failed,
        4 => Status::Delivered,
        5 => Status::Read,
        _ => Status::Sent,
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ChatSummary {
    pub jid: String,
    pub name: String,
    #[ts(type = "number")]
    pub ts: i64,
    #[ts(type = "number")]
    pub unread: i64,
    pub preview: String,
    pub preview_kind: MessageKind,
    pub preview_from_me: bool,
    /// Duration of the newest message when it is an audio; 0 when unknown.
    pub preview_seconds: u32,
    /// Delivery state of the newest message when it is ours.
    pub preview_status: Option<Status>,
    pub is_group: bool,
    pub archived: bool,
    /// The chat with yourself (notes to yourself).
    pub own: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ReactionCount {
    pub emoji: String,
    #[ts(type = "number")]
    pub count: i64,
    pub mine: bool,
}

/// Where a page of older messages ends: the oldest message shown. Its own
/// fields, so a page still loads after that message was renamed or merged.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(export)]
pub struct MessageAnchor {
    #[ts(type = "number")]
    pub ts: i64,
    #[ts(type = "number")]
    pub seq: i64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ChatMessage {
    /// Page cursor.
    #[ts(type = "number")]
    pub seq: i64,
    pub id: String,
    pub chat: String,
    pub sender: String,
    pub sender_name: String,
    pub from_me: bool,
    #[ts(type = "number")]
    pub ts: i64,
    pub kind: MessageKind,
    pub body: String,
    pub file_name: String,
    pub mime: String,
    pub buttons: Vec<MessageButton>,
    /// The card of a location, contact, poll, event or invitation.
    pub details: Option<Details>,
    /// How often the message was forwarded: 0 when it was not, 5 or more
    /// when WhatsApp calls it forwarded many times.
    pub forwarded: u32,
    /// Who the text mentions as `@user`.
    pub mentions: Vec<Mention>,
    /// Audio duration; 0 when unknown or not an audio.
    pub seconds: u32,
    /// Audio loudness per bar (0–100); empty when unknown.
    pub waveform: Vec<u8>,
    /// An audio recorded as a voice message.
    pub voice: bool,
    pub quote: Option<QuotedMessage>,
    pub status: Status,
    pub edited: bool,
    pub revoked: bool,
    pub reactions: Vec<ReactionCount>,
}

/// Someone a message's text mentions as `@` followed by the JID's user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Mention {
    pub jid: String,
    /// Contact, push or chat name, else the phone number.
    pub name: String,
}

/// The message a reply quotes, as shown above the reply.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct QuotedMessage {
    pub id: String,
    /// Author as the reply named it, for sending the reply again.
    pub participant: String,
    /// Author JID, under the phone JID when known.
    pub sender: String,
    pub sender_name: String,
    pub from_me: bool,
    pub kind: MessageKind,
    /// Text, caption or document name; empty when unknown.
    pub text: String,
}

/// What an applied change means for the UI and notifications.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Applied {
    /// Chats whose message list changed.
    pub chats: Vec<String>,
    /// New incoming messages (not from history, not ours).
    pub incoming: Vec<Message>,
    /// Live messages stored now rather than already held: a journal read
    /// that finds some recovered what the socket never carried.
    pub fresh: usize,
    /// A contact's push name changed, which renames chats without touching
    /// their messages.
    pub names: bool,
    /// Polls voted in just now, as `(chat, poll)`: their votes must be read
    /// from the server.
    pub polls: Vec<(String, String)>,
}

impl Applied {
    fn touch(&mut self, chat: &str) {
        if !self.chats.iter().any(|c| c == chat) {
            self.chats.push(chat.to_owned());
        }
    }
}

pub fn is_group(jid: &str) -> bool {
    jid.ends_with("@g.us")
}

/// A message id in whatsmeow's format, for sends and the outbox.
pub fn new_message_id() -> String {
    let bytes: [u8; 8] = rand::random();
    format!("3EB0{}", hex::encode_upper(bytes))
}

pub struct ChatStore {
    conn: Mutex<Connection>,
}

impl ChatStore {
    pub fn open(path: &Path) -> StoreResult<Self> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        Self::with_connection(Connection::open(path)?)
    }

    pub fn in_memory() -> StoreResult<Self> {
        Self::with_connection(Connection::open_in_memory()?)
    }

    fn with_connection(conn: Connection) -> StoreResult<Self> {
        // A restarted session may open the store while the stopping one
        // still writes: wait for its lock instead of failing at once.
        conn.busy_timeout(BUSY_TIMEOUT)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.execute_batch(SCHEMA)?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        // Version 1 stores predate `chats.archived`. Checked, so a migration
        // interrupted after this step can run again.
        if version == 1 && !has_column(&conn, "chats", "archived")? {
            conn.execute_batch("ALTER TABLE chats ADD COLUMN archived INTEGER NOT NULL DEFAULT 0")?;
        }
        // Version 2 stores kept LID chats apart from their phone chats; the
        // journal is read again to learn the mappings and merge them.
        if (1..3).contains(&version) {
            conn.execute(
                "DELETE FROM meta WHERE key = ?
                 AND EXISTS (SELECT 1 FROM chats WHERE jid LIKE '%@lid')",
                [CURSOR],
            )?;
        }
        // Version 3 stores did not keep the kind of quoted messages, and
        // dropped the text of quoted media without a caption.
        if (1..4).contains(&version) {
            add_quote_kinds(&conn)?;
        }
        // Version 4 stores kept business messages, polls, round videos and
        // album photos as unsupported.
        if (1..5).contains(&version) {
            reread_unsupported(&conn)?;
        }
        // Version 5 stores did not keep the duration and waveform of audios.
        if (1..6).contains(&version) {
            add_audio_info(&conn)?;
        }
        // Version 6 stores kept the server's echo of a send to a phone JID,
        // addressed to the contact's LID, as a second chat.
        if (1..7).contains(&version) {
            merge_echoed_lids(&conn)?;
        }
        // Version 7 stores kept senders and push names with their device
        // (`5511:12@s.whatsapp.net`), apart from the contact's other devices.
        if (1..8).contains(&version) {
            strip_devices(&conn)?;
        }
        // Version 8 stores kept what a broadcast list delivered as a chat of
        // its own, named by the list's number.
        if (1..9).contains(&version) {
            merge_broadcast_lists(&conn)?;
        }
        // Version 9 stores kept poll votes and event answers as unsupported
        // messages, poll options as buttons and no button ids; events and
        // invitations were unsupported.
        if (1..10).contains(&version) {
            reread_cards_and_buttons(&conn)?;
        }
        // Version 10 stores did not keep whether a message was forwarded,
        // whom it mentions, the codes buttons copy or what list rows say.
        if (1..11).contains(&version) {
            add_context_info(&conn)?;
        }
        conn.pragma_update(None, "user_version", 11)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn cursor(&self) -> StoreResult<String> {
        self.meta(CURSOR).map(Option::unwrap_or_default)
    }

    pub fn meta(&self, key: &str) -> StoreResult<Option<String>> {
        self.conn
            .lock()
            .unwrap()
            .query_row("SELECT value FROM meta WHERE key = ?", [key], |r| r.get(0))
            .optional()
    }

    pub fn set_meta(&self, key: &str, value: &str) -> StoreResult<()> {
        self.conn.lock().unwrap().execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Tie the store to `value` under `key` (server and instance, or the
    /// linked phone). When it was tied to something else, every chat,
    /// message and cursor is dropped, keeping only the meta keys in `keep`.
    /// Returns whether it was cleared.
    pub fn bind(&self, key: &str, value: &str, keep: &[&str]) -> StoreResult<bool> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let current: Option<String> = tx
            .query_row("SELECT value FROM meta WHERE key = ?", [key], |r| r.get(0))
            .optional()?;
        let cleared = current.is_some_and(|c| c != value);
        if cleared {
            tx.execute_batch(
                "DELETE FROM reactions; DELETE FROM poll_votes; DELETE FROM messages;
                 DELETE FROM chats; DELETE FROM contacts; DELETE FROM lid_map;",
            )?;
            let mut stmt = tx.prepare("SELECT key FROM meta")?;
            let keys: Vec<String> = stmt
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            drop(stmt);
            for k in keys.iter().filter(|k| !keep.contains(&k.as_str())) {
                tx.execute("DELETE FROM meta WHERE key = ?", [k])?;
            }
        }
        tx.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        tx.commit()?;
        Ok(cleared)
    }

    /// Apply live changes; `cursor` (a journal page's end) is saved in the
    /// same transaction so a crash never skips events.
    pub fn apply(
        &self,
        changes: &[Change],
        live: bool,
        cursor: Option<&str>,
    ) -> StoreResult<Applied> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let mut applied = Applied::default();
        for change in changes {
            apply_change(&tx, change, live, &mut applied)?;
        }
        if let Some(cursor) = cursor {
            tx.execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                params![CURSOR, cursor],
            )?;
        }
        tx.commit()?;
        Ok(applied)
    }

    /// History sync: messages, chat names, unread counts and push names.
    pub fn apply_history(&self, history: &History) -> StoreResult<Applied> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let mut applied = Applied::default();
        apply_history(&tx, history, &mut applied)?;
        tx.commit()?;
        Ok(applied)
    }

    /// A journal page, in order, in one transaction with its end `cursor`:
    /// a receipt never lands before the message it confirms, and the cursor
    /// only moves when every event was stored.
    pub fn apply_journal(&self, events: &[Event], cursor: Option<&str>) -> StoreResult<Applied> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let mut applied = Applied::default();
        for event in events {
            match event {
                Event::Changes(changes) => {
                    for change in changes {
                        apply_change(&tx, change, true, &mut applied)?;
                    }
                }
                Event::Receipt(receipt) => {
                    if let Some(chat) = apply_receipt(&tx, receipt)? {
                        applied.touch(&chat);
                    }
                }
                Event::History(history) => apply_history(&tx, history, &mut applied)?,
                Event::PushName { jid, name } if !jid.is_empty() && !name.is_empty() => {
                    applied.names |= upsert_push_name(&tx, &canonical(&tx, jid)?, name)?;
                }
                _ => {}
            }
        }
        if let Some(cursor) = cursor {
            tx.execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                params![CURSOR, cursor],
            )?;
        }
        tx.commit()?;
        Ok(applied)
    }

    /// Receipts move our messages forward; a read-self receipt clears unread.
    /// Returns the chat that changed.
    pub fn apply_receipt(&self, receipt: &Receipt) -> StoreResult<Option<String>> {
        apply_receipt(&self.conn.lock().unwrap(), receipt)
    }

    /// Outbox state of a message the server has not confirmed yet; a
    /// confirmed one (sent, delivered, read) is left alone. Returns whether
    /// it changed.
    pub fn set_status(&self, chat: &str, id: &str, status: Status) -> StoreResult<bool> {
        let conn = self.conn.lock().unwrap();
        let chat = canonical(&conn, chat)?;
        let changed = conn.execute(
            "UPDATE messages SET status = ?3 WHERE chat = ?1 AND id = ?2 AND status < ?4",
            params![chat, id, status_rank(status), status_rank(Status::Sent)],
        )?;
        Ok(changed > 0)
    }

    /// Replace a pending message's local id with the server's.
    pub fn confirm_sent(&self, chat: &str, local: &str, server: &str) -> StoreResult<()> {
        let conn = self.conn.lock().unwrap();
        let chat = canonical(&conn, chat)?;
        if local != server {
            // The live SendMessage event may already have stored it.
            let exists: bool = conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM messages WHERE chat = ?1 AND id = ?2)",
                params![chat, server],
                |r| r.get(0),
            )?;
            if exists {
                // Our copy stays the media cache of the server's row.
                conn.execute(
                    "UPDATE messages SET media_file = local.media_file
                     FROM (SELECT media_file FROM messages WHERE chat = ?1 AND id = ?2) AS local
                     WHERE messages.chat = ?1 AND messages.id = ?3
                        AND messages.media_file = '' AND local.media_file <> ''",
                    params![chat, local, server],
                )?;
                conn.execute(
                    "DELETE FROM messages WHERE chat = ?1 AND id = ?2",
                    params![chat, local],
                )?;
                return Ok(());
            }
            conn.execute(
                "UPDATE messages SET id = ?3 WHERE chat = ?1 AND id = ?2",
                params![chat, local, server],
            )?;
        }
        conn.execute(
            "UPDATE messages SET status = MAX(status, ?3) WHERE chat = ?1 AND id = ?2",
            params![chat, server, status_rank(Status::Sent)],
        )?;
        Ok(())
    }

    /// Remove our own message whose send failed or was never confirmed.
    /// Returns its media cache file (empty without one), or `None` when there
    /// is no such message.
    pub fn discard(&self, chat: &str, id: &str) -> StoreResult<Option<String>> {
        let mut conn = self.conn.lock().unwrap();
        let chat = canonical(&conn, chat)?;
        let tx = conn.transaction()?;
        let media: Option<String> = tx
            .query_row(
                "SELECT media_file FROM messages
                 WHERE chat = ?1 AND id = ?2 AND from_me = 1 AND status IN (?3, ?4)",
                params![
                    chat,
                    id,
                    status_rank(Status::Failed),
                    status_rank(Status::Unknown)
                ],
                |r| r.get(0),
            )
            .optional()?;
        if media.is_some() {
            tx.execute(
                "DELETE FROM messages WHERE chat = ?1 AND id = ?2",
                params![chat, id],
            )?;
            tx.execute(
                "DELETE FROM reactions WHERE chat = ?1 AND target = ?2",
                params![chat, id],
            )?;
            refresh_preview(&tx, &chat)?;
        }
        tx.commit()?;
        Ok(media)
    }

    pub fn mark_read(&self, chat: &str) -> StoreResult<Vec<String>> {
        let conn = self.conn.lock().unwrap();
        let chat = canonical(&conn, chat)?;
        conn.execute("UPDATE chats SET unread = 0 WHERE jid = ?", [&chat])?;
        // The newest incoming messages are enough for the read receipt.
        let mut stmt = conn.prepare(
            "SELECT id FROM messages WHERE chat = ? AND from_me = 0
             ORDER BY ts DESC, seq DESC LIMIT 20",
        )?;
        let ids = stmt.query_map([&chat], |r| r.get(0))?;
        ids.collect()
    }

    /// Chats with unread messages (the WhatsApp Web title count).
    pub fn unread_chats(&self) -> StoreResult<i64> {
        self.conn.lock().unwrap().query_row(
            "SELECT COUNT(*) FROM chats WHERE unread > 0 AND archived = 0",
            [],
            |r| r.get(0),
        )
    }

    pub fn set_contacts(&self, contacts: &[(String, String)]) -> StoreResult<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        for (jid, name) in contacts {
            tx.execute(
                "INSERT INTO contacts (jid, name) VALUES (?1, ?2)
                 ON CONFLICT (jid) DO UPDATE SET name = excluded.name",
                params![jid, name],
            )?;
        }
        tx.commit()
    }

    /// The phone's address book, by name, for sharing a contact.
    pub fn contacts(&self) -> StoreResult<Vec<Contact>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT jid, name FROM contacts
             WHERE name <> '' AND jid LIKE '%@s.whatsapp.net'
             ORDER BY name COLLATE NOCASE, jid",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Contact {
                jid: r.get(0)?,
                name: r.get(1)?,
            })
        })?;
        rows.collect()
    }

    /// Store the votes of a poll as the server served them. A voter's newest
    /// vote wins, and a vote already held is never dropped: the server only
    /// serves the votes it saw. Returns whether anything changed.
    pub fn set_poll_votes(&self, chat: &str, poll: &str, votes: &[PollVote]) -> StoreResult<bool> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let chat = canonical(&tx, chat)?;
        let own = own_chat(&tx)?;
        let mut changed = false;
        for vote in votes {
            let voter = canonical(&tx, &vote.voter)?;
            let voter = if own.as_deref() == Some(voter.as_str()) {
                ""
            } else {
                voter.as_str()
            };
            changed |= upsert_vote(&tx, &chat, poll, voter, &vote.options, vote.ts)?;
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Record our own vote: the names of the options chosen, none to
    /// withdraw it.
    pub fn set_own_vote(
        &self,
        chat: &str,
        poll: &str,
        options: &[String],
        ts: i64,
    ) -> StoreResult<()> {
        let conn = self.conn.lock().unwrap();
        let chat = canonical(&conn, chat)?;
        let hashes: Vec<String> = options.iter().map(|name| option_hash(name)).collect();
        upsert_vote(&conn, &chat, poll, "", &hashes, ts)?;
        Ok(())
    }

    /// Returns whether the name changed.
    pub fn set_push_name(&self, jid: &str, name: &str) -> StoreResult<bool> {
        let conn = self.conn.lock().unwrap();
        upsert_push_name(&conn, &canonical(&conn, jid)?, name)
    }

    /// Replace the archived set. A LID chat with a known phone JID is
    /// archived under it; archived chats without messages are created so
    /// they can still be listed. Returns whether anything changed.
    pub fn set_archived(&self, chats: &[ArchivedChat]) -> StoreResult<bool> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let mut merged = false;
        let mut after = BTreeSet::new();
        for chat in chats {
            if let Some(phone) = &chat.phone_jid {
                merged |= learn_lid(&tx, &chat.jid, phone)?;
            }
            after.insert(canonical(&tx, &chat.jid)?);
        }
        let before: BTreeSet<String> = tx
            .prepare("SELECT jid FROM chats WHERE archived = 1")?
            .query_map([], |r| r.get(0))?
            .collect::<StoreResult<_>>()?;
        if before != after {
            tx.execute("UPDATE chats SET archived = 0 WHERE archived = 1", [])?;
            for jid in &after {
                tx.execute(
                    "INSERT INTO chats (jid, archived) VALUES (?, 1)
                     ON CONFLICT (jid) DO UPDATE SET archived = 1",
                    [jid],
                )?;
            }
        }
        tx.commit()?;
        Ok(merged || before != after)
    }

    /// The phone JID of a known LID, else `jid` itself.
    pub fn canonical(&self, jid: &str) -> StoreResult<String> {
        canonical(&self.conn.lock().unwrap(), jid)
    }

    /// Group subjects only rename group chats.
    pub fn set_chat_names(&self, names: &[(String, String)]) -> StoreResult<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        for (jid, name) in names {
            tx.execute(
                "INSERT INTO chats (jid, name) VALUES (?1, ?2)
                 ON CONFLICT (jid) DO UPDATE SET name = excluded.name",
                params![jid, name],
            )?;
        }
        tx.commit()
    }

    /// Contact, push or chat name, else the phone number.
    pub fn display_name(&self, jid: &str) -> StoreResult<String> {
        display_name(&self.conn.lock().unwrap(), jid)
    }

    pub fn chats(&self) -> StoreResult<Vec<ChatSummary>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT jid, unread, ts, preview, preview_kind, preview_from_me, archived,
                preview_seconds,
                CASE WHEN preview_from_me THEN (SELECT status FROM messages
                    WHERE chat = chats.jid AND from_me = 1 ORDER BY ts DESC, seq DESC LIMIT 1)
                END
             FROM chats WHERE ts > 0 OR archived = 1 ORDER BY ts DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get::<_, String>(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get::<_, Option<i64>>(8)?,
                ))
            })?
            .collect::<StoreResult<Vec<_>>>()?;
        let own_jid = own_chat(&conn)?;
        rows.into_iter()
            .map(
                |(jid, unread, ts, preview, kind, from_me, archived, seconds, status)| {
                    let own = own_jid.as_deref() == Some(jid.as_str());
                    let preview_status = status.map(|rank| shown_status(rank_status(rank), own));
                    Ok(ChatSummary {
                        name: display_name(&conn, &jid)?,
                        is_group: is_group(&jid),
                        jid,
                        ts,
                        unread,
                        preview,
                        preview_kind: MessageKind::parse(&kind),
                        preview_from_me: from_me,
                        preview_seconds: seconds,
                        preview_status,
                        archived,
                        own,
                    })
                },
            )
            .collect()
    }

    /// The newest `limit` messages before `before` (a `seq`), oldest first.
    pub fn messages(
        &self,
        chat: &str,
        before: Option<MessageAnchor>,
        limit: u32,
    ) -> StoreResult<Vec<ChatMessage>> {
        let conn = self.conn.lock().unwrap();
        let chat = canonical(&conn, chat)?;
        let chat = chat.as_str();
        let mut stmt = conn.prepare(
            "SELECT * FROM messages WHERE chat = ?1 AND (?2 IS NULL OR (ts, seq) < (?2, ?3))
             ORDER BY ts DESC, seq DESC LIMIT ?4",
        )?;
        let (ts, seq) = (before.map(|a| a.ts), before.map(|a| a.seq));
        let mut list = stmt
            .query_map(params![chat, ts, seq, limit], row_to_message)?
            .collect::<StoreResult<Vec<_>>>()?;
        list.reverse();
        let own_jid = own_chat(&conn)?;
        let own = own_jid.as_deref() == Some(chat);
        for message in &mut list {
            if message.from_me {
                message.status = shown_status(message.status, own);
            }
            if !message.from_me {
                message.sender_name = display_name(&conn, &message.sender)?;
            }
            if let Some(quote) = &mut message.quote {
                resolve_quote(&conn, chat, own_jid.as_deref(), quote)?;
            }
            message.reactions = reactions(&conn, chat, &message.id)?;
            tally_votes(&conn, message)?;
            for mention in &mut message.mentions {
                mention.name = display_name(&conn, &canonical(&conn, &mention.jid)?)?;
            }
        }
        Ok(list)
    }

    pub fn message(&self, chat: &str, id: &str) -> StoreResult<Option<ChatMessage>> {
        let conn = self.conn.lock().unwrap();
        let chat = canonical(&conn, chat)?;
        let mut message = conn
            .query_row(
                "SELECT * FROM messages WHERE chat = ?1 AND id = ?2",
                params![chat, id],
                row_to_message,
            )
            .optional()?;
        if let Some(message) = &mut message {
            tally_votes(&conn, message)?;
        }
        Ok(message)
    }

    /// The proto message (for `/message/downloadmedia`) and cached file.
    pub fn media(&self, chat: &str, id: &str) -> StoreResult<Option<(Value, String)>> {
        let conn = self.conn.lock().unwrap();
        let chat = canonical(&conn, chat)?;
        conn.query_row(
            "SELECT raw, media_file FROM messages WHERE chat = ?1 AND id = ?2",
            params![chat, id],
            |r| {
                let raw: String = r.get(0)?;
                Ok((serde_json::from_str(&raw).unwrap_or(Value::Null), r.get(1)?))
            },
        )
        .optional()
    }

    pub fn set_media_file(&self, chat: &str, id: &str, file: &str) -> StoreResult<()> {
        let conn = self.conn.lock().unwrap();
        let chat = canonical(&conn, chat)?;
        conn.execute(
            "UPDATE messages SET media_file = ?3 WHERE chat = ?1 AND id = ?2",
            params![chat, id, file],
        )?;
        Ok(())
    }

    /// whatsmeow `MessageInfo` of the oldest stored message, the anchor of
    /// `POST /chat/history-sync`.
    pub fn oldest_anchor(&self, chat: &str) -> StoreResult<Option<Value>> {
        let conn = self.conn.lock().unwrap();
        let chat = canonical(&conn, chat)?;
        let chat = chat.as_str();
        conn.query_row(
            "SELECT id, sender, from_me, ts FROM messages WHERE chat = ?
             AND status >= 3 ORDER BY ts ASC, seq ASC LIMIT 1",
            [chat],
            |r| {
                let (id, sender, from_me, ts): (String, String, bool, i64) =
                    (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
                let time = chrono::DateTime::from_timestamp(ts, 0)
                    .unwrap_or_default()
                    .to_rfc3339();
                Ok(json!({
                    "Chat": chat,
                    "Sender": sender,
                    "IsFromMe": from_me,
                    "IsGroup": is_group(chat),
                    "ID": id,
                    "Timestamp": time,
                }))
            },
        )
        .optional()
    }
}

fn apply_history(conn: &Connection, history: &History, applied: &mut Applied) -> StoreResult<()> {
    for (lid, pn) in &history.lid_map {
        if learn_lid(conn, lid, pn)? {
            applied.touch(pn);
        }
    }
    for chat in &history.chats {
        let jid = canonical(conn, &chat.jid)?;
        // An on-demand sync carries the counts of when those messages were new.
        let unread = (!history.on_demand).then_some(chat.unread);
        conn.execute(
            "INSERT INTO chats (jid, name, ts, unread) VALUES (?1, ?2, ?3, COALESCE(?4, 0))
             ON CONFLICT (jid) DO UPDATE SET
                name = CASE WHEN excluded.name <> '' THEN excluded.name ELSE chats.name END,
                ts = MAX(chats.ts, excluded.ts),
                unread = COALESCE(?4, chats.unread)",
            params![jid, chat.name, chat.ts, unread],
        )?;
        for change in &chat.messages {
            apply_change(conn, change, false, applied)?;
        }
        applied.touch(&jid);
    }
    for (jid, name) in &history.push_names {
        upsert_push_name(conn, &canonical(conn, jid)?, name)?;
    }
    Ok(())
}

/// The phone JID of a known LID, else `jid` itself, without its device.
fn canonical(conn: &Connection, jid: &str) -> StoreResult<String> {
    let jid = bare_jid(jid);
    if !is_lid(&jid) {
        return Ok(jid);
    }
    Ok(conn
        .query_row("SELECT pn FROM lid_map WHERE lid = ?", [&jid], |r| r.get(0))
        .optional()?
        .unwrap_or(jid))
}

/// Record that `lid` and `pn` name the same contact and move whatever was
/// stored under the LID to the phone JID. Returns whether anything changed.
fn learn_lid(conn: &Connection, lid: &str, pn: &str) -> StoreResult<bool> {
    if !is_lid(lid) || !is_phone(pn) {
        return Ok(false);
    }
    let learned = conn.execute(
        "INSERT INTO lid_map (lid, pn) VALUES (?1, ?2)
         ON CONFLICT (lid) DO UPDATE SET pn = excluded.pn WHERE lid_map.pn <> excluded.pn",
        params![lid, pn],
    )? > 0;
    if !learned {
        return Ok(false);
    }
    // A message both chats hold keeps the phone chat's copy, with the
    // furthest status: receipts may have reached only the LID copy.
    conn.execute(
        "UPDATE messages SET status = lid.status
         FROM (SELECT id, status FROM messages WHERE chat = ?1) AS lid
         WHERE messages.chat = ?2 AND messages.id = lid.id AND lid.status > messages.status",
        params![lid, pn],
    )?;
    for sql in [
        "UPDATE OR IGNORE messages SET chat = ?2 WHERE chat = ?1",
        "UPDATE messages SET sender = ?2 WHERE sender = ?1",
        "UPDATE OR IGNORE reactions SET chat = ?2 WHERE chat = ?1",
        "UPDATE OR IGNORE reactions SET sender = ?2 WHERE sender = ?1",
        "UPDATE OR IGNORE poll_votes SET chat = ?2 WHERE chat = ?1",
        "UPDATE OR IGNORE poll_votes SET voter = ?2 WHERE voter = ?1",
    ] {
        conn.execute(sql, params![lid, pn])?;
    }
    for sql in [
        "DELETE FROM messages WHERE chat = ?",
        "DELETE FROM reactions WHERE chat = ?1 OR sender = ?1",
        "DELETE FROM poll_votes WHERE chat = ?1 OR voter = ?1",
    ] {
        conn.execute(sql, [lid])?;
    }
    let merged = conn.execute(
        "INSERT INTO chats (jid, name, ts, unread, archived)
         SELECT ?2, name, ts, unread, archived FROM chats WHERE jid = ?1
         ON CONFLICT (jid) DO UPDATE SET
            name = CASE WHEN chats.name = '' THEN excluded.name ELSE chats.name END,
            ts = MAX(chats.ts, excluded.ts),
            unread = MAX(chats.unread, excluded.unread),
            archived = MAX(chats.archived, excluded.archived)",
        params![lid, pn],
    )? > 0;
    conn.execute("DELETE FROM chats WHERE jid = ?", [lid])?;
    conn.execute(
        "INSERT INTO contacts (jid, push_name)
         SELECT ?2, push_name FROM contacts WHERE jid = ?1 AND push_name <> ''
         ON CONFLICT (jid) DO UPDATE SET push_name =
            CASE WHEN contacts.push_name = '' THEN excluded.push_name ELSE contacts.push_name END",
        params![lid, pn],
    )?;
    if merged {
        refresh_preview(conn, pn)?;
    }
    Ok(true)
}

/// The stored chat a receipt is about. One-to-one receipts may name the
/// contact's LID while the messages are stored under the phone JID, so an
/// unknown direct chat is found through the message IDs.
fn receipt_chat(conn: &Connection, receipt: &Receipt) -> StoreResult<Option<String>> {
    let chat = canonical(conn, &receipt.chat)?;
    for id in &receipt.ids {
        let known: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM messages WHERE chat = ?1 AND id = ?2)",
            params![chat, id],
            |r| r.get(0),
        )?;
        if known {
            return Ok(Some(chat));
        }
    }
    if is_group(&chat) {
        return Ok(None);
    }
    for id in &receipt.ids {
        let found: Option<String> = conn
            .query_row(
                "SELECT chat FROM messages WHERE id = ?1 AND chat NOT LIKE '%@g.us' LIMIT 1",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}

fn apply_receipt(conn: &Connection, receipt: &Receipt) -> StoreResult<Option<String>> {
    let Some(chat) = receipt_chat(conn, receipt)? else {
        return Ok(None);
    };
    let changed = if receipt.read_self {
        conn.execute(
            "UPDATE chats SET unread = 0 WHERE jid = ? AND unread <> 0",
            [&chat],
        )? > 0
    } else {
        let mut changed = false;
        for id in &receipt.ids {
            changed |= conn.execute(
                "UPDATE messages SET status = ?3
                 WHERE chat = ?1 AND id = ?2 AND from_me = 1 AND status < ?3",
                params![chat, id, status_rank(receipt.status)],
            )? > 0;
        }
        changed
    };
    Ok(changed.then_some(chat))
}

/// The chat with the linked number itself ("message yourself").
fn own_chat(conn: &Connection) -> StoreResult<Option<String>> {
    let owner: Option<String> = conn
        .query_row("SELECT value FROM meta WHERE key = ?", [BIND_OWNER], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(owner.map(|o| format!("{o}@s.whatsapp.net")))
}

// WhatsApp sends no usable receipt for notes to yourself; they count as read
// once sent, as the phone shows them.
fn shown_status(status: Status, own: bool) -> Status {
    if own && matches!(status, Status::Sent | Status::Delivered) {
        Status::Read
    } else {
        status
    }
}

/// Returns whether the stored name changed.
fn upsert_push_name(conn: &Connection, jid: &str, name: &str) -> StoreResult<bool> {
    let changed = conn.execute(
        "INSERT INTO contacts (jid, push_name) VALUES (?1, ?2)
         ON CONFLICT (jid) DO UPDATE SET push_name = excluded.push_name
         WHERE contacts.push_name IS NOT excluded.push_name",
        params![jid, name],
    )?;
    Ok(changed > 0)
}

fn display_name(conn: &Connection, jid: &str) -> StoreResult<String> {
    let found: Option<String> = conn
        .query_row(
            "SELECT COALESCE(
                NULLIF((SELECT name FROM contacts WHERE jid = ?1), ''),
                NULLIF((SELECT name FROM chats WHERE jid = ?1), ''),
                NULLIF((SELECT push_name FROM contacts WHERE jid = ?1), ''))",
            [jid],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    Ok(found.unwrap_or_else(|| {
        let user = jid.split(['@', ':']).next().unwrap_or(jid);
        if is_group(jid) || !user.chars().all(|c| c.is_ascii_digit()) {
            user.to_owned()
        } else {
            format!("+{user}")
        }
    }))
}

fn reactions(conn: &Connection, chat: &str, target: &str) -> StoreResult<Vec<ReactionCount>> {
    let mut stmt = conn.prepare(
        "SELECT emoji, COUNT(*), MAX(sender = '') FROM reactions
         WHERE chat = ?1 AND target = ?2 GROUP BY emoji ORDER BY COUNT(*) DESC",
    )?;
    let rows = stmt.query_map(params![chat, target], |r| {
        Ok(ReactionCount {
            emoji: r.get(0)?,
            count: r.get(1)?,
            mine: r.get(2)?,
        })
    })?;
    rows.collect()
}

/// Store `voter`'s vote unless a newer one is held. Returns whether the
/// options held for the voter changed.
fn upsert_vote(
    conn: &Connection,
    chat: &str,
    poll: &str,
    voter: &str,
    options: &[String],
    ts: i64,
) -> StoreResult<bool> {
    let chosen: BTreeSet<&str> = options.iter().map(String::as_str).collect();
    let chosen = json!(chosen).to_string();
    let held: Option<(String, i64)> = conn
        .query_row(
            "SELECT options, ts FROM poll_votes WHERE chat = ?1 AND poll = ?2 AND voter = ?3",
            params![chat, poll, voter],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if held.as_ref().is_some_and(|(_, at)| *at > ts) {
        return Ok(false);
    }
    conn.execute(
        "INSERT INTO poll_votes (chat, poll, voter, options, ts) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (chat, poll, voter) DO UPDATE SET options = excluded.options, ts = excluded.ts",
        params![chat, poll, voter, chosen, ts],
    )?;
    Ok(held.is_none_or(|(options, _)| options != chosen))
}

/// Count the votes held for a poll message into its options.
fn tally_votes(conn: &Connection, message: &mut ChatMessage) -> StoreResult<()> {
    let Some(Details::Poll {
        options, voters, ..
    }) = &mut message.details
    else {
        return Ok(());
    };
    let votes = conn
        .prepare_cached(
            "SELECT voter, options FROM poll_votes WHERE chat = ?1 AND poll = ?2
             ORDER BY ts, voter",
        )?
        .query_map(params![message.chat, message.id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<StoreResult<Vec<_>>>()?;
    let hashes: Vec<String> = options.iter().map(|o| option_hash(&o.name)).collect();
    for (voter, chosen) in votes {
        let chosen: Vec<String> = serde_json::from_str(&chosen).unwrap_or_default();
        let mut voted = false;
        for (option, hash) in options.iter_mut().zip(&hashes) {
            if !chosen.contains(hash) {
                continue;
            }
            voted = true;
            option.votes += 1;
            if voter.is_empty() {
                option.mine = true;
            } else {
                option.voters.push(display_name(conn, &voter)?);
            }
        }
        *voters += u32::from(voted);
    }
    Ok(())
}

fn row_to_message(r: &Row<'_>) -> rusqlite::Result<ChatMessage> {
    let quote_id: String = r.get("quote_id")?;
    let kind = MessageKind::parse(&r.get::<_, String>("kind")?);
    let revoked: bool = r.get("revoked")?;
    // Only cards read their proto again.
    let card = if kind.is_card() && !revoked {
        serde_json::from_str::<Value>(&r.get::<_, String>("raw")?)
            .ok()
            .and_then(|raw| details(&raw))
    } else {
        None
    };
    Ok(ChatMessage {
        seq: r.get("seq")?,
        id: r.get("id")?,
        chat: r.get("chat")?,
        sender: r.get("sender")?,
        sender_name: String::new(),
        from_me: r.get("from_me")?,
        ts: r.get("ts")?,
        kind,
        body: r.get("body")?,
        file_name: r.get("file_name")?,
        mime: r.get("mime")?,
        buttons: serde_json::from_str(&r.get::<_, String>("buttons")?).unwrap_or_default(),
        details: card,
        forwarded: r.get("forwarded")?,
        mentions: serde_json::from_str::<Vec<String>>(&r.get::<_, String>("mentions")?)
            .unwrap_or_default()
            .into_iter()
            .map(|jid| Mention {
                jid,
                name: String::new(),
            })
            .collect(),
        seconds: r.get("seconds")?,
        waveform: r.get("waveform")?,
        voice: r.get("voice")?,
        quote: (!quote_id.is_empty())
            .then(|| -> rusqlite::Result<QuotedMessage> {
                let participant: String = r.get("quote_participant")?;
                Ok(QuotedMessage {
                    id: quote_id,
                    sender: participant.clone(),
                    participant,
                    sender_name: String::new(),
                    from_me: false,
                    kind: MessageKind::parse(&r.get::<_, String>("quote_kind")?),
                    text: r.get("quote_text")?,
                })
            })
            .transpose()?,
        status: rank_status(r.get("status")?),
        edited: r.get("edited")?,
        revoked,
        reactions: Vec::new(),
    })
}

/// Show a quote with the quoted message when it is stored (its current
/// text, a caption-less file by name), else with what the reply carried,
/// and name its author.
fn resolve_quote(
    conn: &Connection,
    chat: &str,
    own_jid: Option<&str>,
    quote: &mut QuotedMessage,
) -> StoreResult<()> {
    let stored = conn
        .query_row(
            "SELECT from_me, sender, kind, body, file_name, revoked FROM messages
             WHERE chat = ?1 AND id = ?2",
            params![chat, quote.id],
            |r| {
                Ok((
                    r.get::<_, bool>(0)?,
                    r.get::<_, String>(1)?,
                    MessageKind::parse(&r.get::<_, String>(2)?),
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, bool>(5)?,
                ))
            },
        )
        .optional()?;
    match stored {
        Some((from_me, sender, kind, body, file_name, revoked)) => {
            quote.from_me = from_me;
            quote.sender = sender;
            // A deleted message keeps the copy the reply carried.
            if !revoked {
                quote.kind = kind;
                quote.text = if body.is_empty() && kind == MessageKind::Document {
                    file_name
                } else {
                    body
                };
            }
        }
        None => {
            quote.sender = canonical(conn, &quote.participant)?;
            quote.from_me = own_jid.is_some_and(|own| own == quote.sender);
        }
    }
    if quote.from_me {
        quote.sender.clear();
    } else {
        if quote.sender.is_empty() {
            quote.sender = chat.to_owned();
        }
        quote.sender_name = display_name(conn, &quote.sender)?;
    }
    Ok(())
}

/// Add `messages.quote_kind` and fill the kind and text of stored quotes from
/// each reply's proto, in one transaction with the version bump.
/// How long a write waits for another connection's lock.
const BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

fn has_column(conn: &Connection, table: &str, column: &str) -> StoreResult<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
        params![table, column],
        |r| r.get(0),
    )
}

fn add_quote_kinds(conn: &Connection) -> StoreResult<()> {
    let tx = conn.unchecked_transaction()?;
    let has_column: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info('messages') WHERE name = 'quote_kind')",
        [],
        |r| r.get(0),
    )?;
    if !has_column {
        tx.execute_batch(
            "ALTER TABLE messages ADD COLUMN quote_kind TEXT NOT NULL DEFAULT 'text'",
        )?;
    }
    {
        let mut select = tx.prepare("SELECT seq, raw FROM messages WHERE quote_id <> ''")?;
        let mut update =
            tx.prepare("UPDATE messages SET quote_kind = ?2, quote_text = ?3 WHERE seq = ?1")?;
        let mut rows = select.query([])?;
        while let Some(row) = rows.next()? {
            let raw: String = row.get(1)?;
            let Some(quote) = serde_json::from_str(&raw)
                .ok()
                .and_then(|v| quote_of_raw(&v))
            else {
                continue;
            };
            update.execute(params![
                row.get::<_, i64>(0)?,
                quote.kind.as_str(),
                quote.text
            ])?;
        }
    }
    tx.pragma_update(None, "user_version", 4)?;
    tx.commit()
}

/// Add `messages.buttons` and read again what was stored as unsupported:
/// business messages, polls, round videos and album photos, and the quotes
/// of them; in one transaction with the version bump. An album's opening
/// message is dropped: its photos and videos are messages of their own.
fn reread_unsupported(conn: &Connection) -> StoreResult<()> {
    let tx = conn.unchecked_transaction()?;
    let has_column: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info('messages') WHERE name = 'buttons')",
        [],
        |r| r.get(0),
    )?;
    if !has_column {
        tx.execute_batch("ALTER TABLE messages ADD COLUMN buttons TEXT NOT NULL DEFAULT '[]'")?;
    }
    reread(&tx)?;
    tx.pragma_update(None, "user_version", 5)?;
    tx.commit()
}

/// Read again what was stored as unsupported (events, invitations and newer
/// polls are cards now; poll votes and event answers are no messages and are
/// dropped) and the buttons of every message: poll options are no longer
/// buttons, and quick replies carry the id that answers them. In one
/// transaction with the version bump.
fn reread_cards_and_buttons(conn: &Connection) -> StoreResult<()> {
    let tx = conn.unchecked_transaction()?;
    reread(&tx)?;
    reread_buttons(&tx)?;
    tx.pragma_update(None, "user_version", 10)?;
    tx.commit()
}

/// Add `messages.forwarded` and `messages.mentions`, fill them from the
/// stored protos and read the buttons again, which now carry the code they
/// copy and the description and section of list rows. In one transaction
/// with the version bump.
fn add_context_info(conn: &Connection) -> StoreResult<()> {
    let tx = conn.unchecked_transaction()?;
    for (column, ddl) in [
        (
            "forwarded",
            "ALTER TABLE messages ADD COLUMN forwarded INTEGER NOT NULL DEFAULT 0",
        ),
        (
            "mentions",
            "ALTER TABLE messages ADD COLUMN mentions TEXT NOT NULL DEFAULT '[]'",
        ),
    ] {
        if !has_column(&tx, "messages", column)? {
            tx.execute_batch(ddl)?;
        }
    }
    let mut found = Vec::new();
    {
        let mut select = tx.prepare(
            "SELECT seq, raw FROM messages
             WHERE raw LIKE '%\"isForwarded\"%' OR raw LIKE '%\"mentionedJID\"%'",
        )?;
        let mut rows = select.query([])?;
        while let Some(row) = rows.next()? {
            let raw: String = row.get(1)?;
            let Ok(raw) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            let (forwarded, mentions) = context_of_raw(&raw);
            if forwarded > 0 || !mentions.is_empty() {
                found.push((
                    row.get::<_, i64>(0)?,
                    forwarded,
                    json!(mentions).to_string(),
                ));
            }
        }
    }
    for (seq, forwarded, mentions) in found {
        tx.execute(
            "UPDATE messages SET forwarded = ?2, mentions = ?3 WHERE seq = ?1",
            params![seq, forwarded, mentions],
        )?;
    }
    reread_buttons(&tx)?;
    tx.pragma_update(None, "user_version", 11)?;
    tx.commit()
}

/// Read the buttons of every message that has some again from its proto.
fn reread_buttons(tx: &Connection) -> StoreResult<()> {
    let mut found = Vec::new();
    {
        let mut select = tx.prepare(
            "SELECT seq, raw FROM messages WHERE buttons <> '[]' AND kind <> 'unsupported'",
        )?;
        let mut rows = select.query([])?;
        while let Some(row) = rows.next()? {
            let raw: String = row.get(1)?;
            let raw = serde_json::from_str::<Value>(&raw).unwrap_or(Value::Null);
            found.push((
                row.get::<_, i64>(0)?,
                json!(shown(&raw).buttons).to_string(),
            ));
        }
    }
    for (seq, buttons) in found {
        tx.execute(
            "UPDATE messages SET buttons = ?2 WHERE seq = ?1",
            params![seq, buttons],
        )?;
    }
    Ok(())
}

/// Read the messages stored as unsupported, and the quotes of them, again
/// from their protos. What is no message of its own is deleted.
fn reread(tx: &Connection) -> StoreResult<()> {
    let mut chats = BTreeSet::new();
    let mut found = Vec::new();
    {
        let mut select =
            tx.prepare("SELECT seq, chat, raw FROM messages WHERE kind = 'unsupported'")?;
        let mut rows = select.query([])?;
        while let Some(row) = rows.next()? {
            let raw: String = row.get(2)?;
            let Ok(raw) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            let now = shown(&raw);
            if now.skipped || now.kind != MessageKind::Unsupported {
                found.push((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, now));
            }
        }
    }
    for (seq, chat, now) in found {
        if now.skipped {
            tx.execute("DELETE FROM messages WHERE seq = ?", [seq])?;
        } else {
            tx.execute(
                "UPDATE messages SET kind = ?2, body = ?3, file_name = ?4, mime = ?5, buttons = ?6
                 WHERE seq = ?1",
                params![
                    seq,
                    now.kind.as_str(),
                    now.body,
                    now.file_name,
                    now.mime,
                    json!(now.buttons).to_string()
                ],
            )?;
        }
        chats.insert(chat);
    }
    let mut quotes = Vec::new();
    {
        let mut select =
            tx.prepare("SELECT seq, raw FROM messages WHERE quote_kind = 'unsupported'")?;
        let mut rows = select.query([])?;
        while let Some(row) = rows.next()? {
            let raw: String = row.get(1)?;
            if let Some(quote) = serde_json::from_str(&raw)
                .ok()
                .and_then(|v| quote_of_raw(&v))
            {
                quotes.push((row.get::<_, i64>(0)?, quote));
            }
        }
    }
    for (seq, quote) in quotes {
        tx.execute(
            "UPDATE messages SET quote_kind = ?2, quote_text = ?3 WHERE seq = ?1",
            params![seq, quote.kind.as_str(), quote.text],
        )?;
    }
    for chat in chats {
        refresh_preview(tx, &chat)?;
    }
    Ok(())
}

/// Add the audio columns and fill them from the stored protos, in one
/// transaction with the version bump.
fn add_audio_info(conn: &Connection) -> StoreResult<()> {
    let tx = conn.unchecked_transaction()?;
    for (table, column, ddl) in [
        (
            "messages",
            "seconds",
            "ALTER TABLE messages ADD COLUMN seconds INTEGER NOT NULL DEFAULT 0",
        ),
        (
            "messages",
            "waveform",
            "ALTER TABLE messages ADD COLUMN waveform BLOB NOT NULL DEFAULT x''",
        ),
        (
            "messages",
            "voice",
            "ALTER TABLE messages ADD COLUMN voice INTEGER NOT NULL DEFAULT 0",
        ),
        (
            "chats",
            "preview_seconds",
            "ALTER TABLE chats ADD COLUMN preview_seconds INTEGER NOT NULL DEFAULT 0",
        ),
    ] {
        let exists: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
            params![table, column],
            |r| r.get(0),
        )?;
        if !exists {
            tx.execute_batch(ddl)?;
        }
    }
    let mut found = Vec::new();
    {
        let mut select = tx.prepare("SELECT seq, raw FROM messages WHERE kind = 'audio'")?;
        let mut rows = select.query([])?;
        while let Some(row) = rows.next()? {
            let raw: String = row.get(1)?;
            if let Some(audio) = serde_json::from_str(&raw).ok().and_then(|v| audio_info(&v)) {
                found.push((row.get::<_, i64>(0)?, audio));
            }
        }
    }
    for (seq, audio) in found {
        tx.execute(
            "UPDATE messages SET seconds = ?2, waveform = ?3, voice = ?4 WHERE seq = ?1",
            params![seq, audio.seconds, audio.waveform, audio.voice],
        )?;
    }
    let chats = tx
        .prepare("SELECT jid FROM chats WHERE preview_kind = 'audio'")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<StoreResult<Vec<_>>>()?;
    for chat in chats {
        refresh_preview(&tx, &chat)?;
    }
    tx.pragma_update(None, "user_version", 6)?;
    tx.commit()
}

/// Store senders, reaction authors and push names under the bare JID, in one
/// transaction with the version bump.
fn strip_devices(conn: &Connection) -> StoreResult<()> {
    let tx = conn.unchecked_transaction()?;
    let device = |column: &str, table: &str| -> StoreResult<Vec<String>> {
        tx.prepare(&format!(
            "SELECT DISTINCT {column} FROM {table}
             WHERE {column} LIKE '%:%@%' OR {column} LIKE '%.%@%'"
        ))?
        .query_map([], |r| r.get(0))?
        .collect()
    };
    let mut jids = BTreeSet::new();
    jids.extend(device("sender", "messages")?);
    jids.extend(device("sender", "reactions")?);
    jids.extend(device("jid", "contacts")?);
    for jid in jids {
        let bare = canonical(&tx, &jid)?;
        if bare == jid {
            continue;
        }
        tx.execute(
            "UPDATE messages SET sender = ?2 WHERE sender = ?1",
            params![jid, bare],
        )?;
        tx.execute(
            "UPDATE OR IGNORE reactions SET sender = ?2 WHERE sender = ?1",
            params![jid, bare],
        )?;
        tx.execute("DELETE FROM reactions WHERE sender = ?", [&jid])?;
        tx.execute(
            "INSERT INTO contacts (jid, name, push_name)
             SELECT ?2, name, push_name FROM contacts WHERE jid = ?1
             ON CONFLICT (jid) DO UPDATE SET
                name = CASE WHEN contacts.name = '' THEN excluded.name ELSE contacts.name END,
                push_name = CASE WHEN contacts.push_name = '' THEN excluded.push_name
                    ELSE contacts.push_name END",
            params![jid, bare],
        )?;
        tx.execute("DELETE FROM contacts WHERE jid = ?", [&jid])?;
    }
    tx.pragma_update(None, "user_version", 8)?;
    tx.commit()
}

/// Move what each broadcast list delivered to the chat with its sender and
/// drop the list chats, in one transaction with the version bump. A list's
/// unread count follows its newest message.
fn merge_broadcast_lists(conn: &Connection) -> StoreResult<()> {
    let tx = conn.unchecked_transaction()?;
    let senders = tx
        .prepare(
            "SELECT chat, sender, MAX(ts) FROM messages
             WHERE chat LIKE '%@broadcast' AND from_me = 0
             GROUP BY chat, sender ORDER BY chat, MAX(ts) DESC",
        )?
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?
        .collect::<StoreResult<Vec<_>>>()?;
    let mut newest_of = BTreeSet::new();
    for (list, sender, ts) in senders {
        let chat = canonical(&tx, &sender)?;
        if !(is_phone(&chat) || is_lid(&chat)) {
            continue;
        }
        tx.execute(
            "UPDATE OR IGNORE reactions SET chat = ?3 WHERE chat = ?1 AND target IN
                (SELECT id FROM messages WHERE chat = ?1 AND from_me = 0 AND sender = ?2)",
            params![list, sender, chat],
        )?;
        tx.execute(
            "UPDATE OR IGNORE messages SET chat = ?3
             WHERE chat = ?1 AND from_me = 0 AND sender = ?2",
            params![list, sender, chat],
        )?;
        let newest = newest_of.insert(list.clone());
        tx.execute(
            "INSERT INTO chats (jid, ts, unread)
             VALUES (?2, ?3, COALESCE((SELECT unread FROM chats WHERE jid = ?1 AND ?4), 0))
             ON CONFLICT (jid) DO UPDATE SET
                ts = MAX(chats.ts, excluded.ts),
                unread = chats.unread + excluded.unread",
            params![list, chat, ts, newest],
        )?;
        refresh_preview(&tx, &chat)?;
    }
    tx.execute_batch(
        "DELETE FROM reactions WHERE chat LIKE '%@broadcast';
         DELETE FROM messages WHERE chat LIKE '%@broadcast';
         DELETE FROM chats WHERE jid LIKE '%@broadcast';",
    )?;
    tx.pragma_update(None, "user_version", 9)?;
    tx.commit()
}

/// Merge each LID chat holding our own messages whose copies sit in exactly
/// one phone chat into that chat.
fn merge_echoed_lids(conn: &Connection) -> StoreResult<()> {
    let tx = conn.unchecked_transaction()?;
    let pairs = tx
        .prepare(
            "SELECT lid.chat, MIN(pn.chat) FROM messages AS lid
             JOIN messages AS pn ON pn.id = lid.id AND pn.from_me = 1
                AND pn.chat LIKE '%@s.whatsapp.net'
             WHERE lid.chat LIKE '%@lid' AND lid.from_me = 1
             GROUP BY lid.chat HAVING COUNT(DISTINCT pn.chat) = 1",
        )?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<StoreResult<Vec<_>>>()?;
    for (lid, pn) in pairs {
        learn_lid(&tx, &lid, &pn)?;
    }
    tx.pragma_update(None, "user_version", 7)?;
    tx.commit()
}

/// Recompute a chat's preview from its newest message.
fn refresh_preview(conn: &Connection, chat: &str) -> StoreResult<()> {
    conn.execute(
        "UPDATE chats SET (preview, preview_kind, preview_from_me, preview_seconds) = (
            SELECT CASE WHEN revoked = 1 THEN '' ELSE body END, kind, from_me, seconds
            FROM messages WHERE chat = ?1 ORDER BY ts DESC, seq DESC LIMIT 1)
         WHERE jid = ?1 AND EXISTS (SELECT 1 FROM messages WHERE chat = ?1)",
        [chat],
    )?;
    Ok(())
}

/// `change` with its chat and sender under their phone JIDs.
fn canonical_change(conn: &Connection, change: &Change) -> StoreResult<Change> {
    let mut change = change.clone();
    match &mut change {
        Change::New(m) => {
            m.chat = canonical(conn, &m.chat)?;
            m.sender = canonical(conn, &m.sender)?;
        }
        Change::Reaction { chat, sender, .. } => {
            *chat = canonical(conn, chat)?;
            *sender = canonical(conn, sender)?;
        }
        Change::Edit { chat, .. }
        | Change::Revoke { chat, .. }
        | Change::PollUpdate { chat, .. } => *chat = canonical(conn, chat)?,
        Change::Alias { .. } => {}
    }
    Ok(change)
}

/// Our own message echoed under a LID the store does not know, while its
/// outbox copy sits in a phone chat: the server sent to the LID that
/// WhatsApp resolved for the number, so both name the same contact.
fn learn_from_echo(conn: &Connection, change: &Change, out: &mut Applied) -> StoreResult<()> {
    let Change::New(m) = change else {
        return Ok(());
    };
    if !m.from_me || !is_lid(&m.chat) || canonical(conn, &m.chat)? != m.chat {
        return Ok(());
    }
    let phone: Option<String> = conn
        .query_row(
            "SELECT chat FROM messages
             WHERE id = ?1 AND from_me = 1 AND chat LIKE '%@s.whatsapp.net' LIMIT 1",
            [&m.id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(pn) = phone
        && learn_lid(conn, &m.chat, &pn)?
    {
        out.touch(&pn);
    }
    Ok(())
}

/// The outbox copy of a media message has no media proto: take the one the
/// server echoed, so the file can be downloaded again once our cached copy
/// is gone.
fn adopt_media_proto(conn: &Connection, echo: &Message) -> StoreResult<()> {
    if !echo.from_me || media_message(&echo.raw).is_none() {
        return Ok(());
    }
    let held: Option<String> = conn
        .query_row(
            "SELECT raw FROM messages WHERE chat = ?1 AND id = ?2 AND from_me = 1 AND revoked = 0",
            params![echo.chat, echo.id],
            |r| r.get(0),
        )
        .optional()?;
    let has_proto = held
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .is_none_or(|raw| media_message(&raw).is_some());
    if !has_proto {
        conn.execute(
            "UPDATE messages SET raw = ?3 WHERE chat = ?1 AND id = ?2",
            params![echo.chat, echo.id, echo.raw.to_string()],
        )?;
    }
    Ok(())
}

fn apply_change(
    conn: &Connection,
    change: &Change,
    live: bool,
    out: &mut Applied,
) -> StoreResult<()> {
    learn_from_echo(conn, change, out)?;
    match &canonical_change(conn, change)? {
        Change::Alias { lid, pn } => {
            if learn_lid(conn, lid, pn)? {
                out.touch(pn);
            }
        }
        Change::New(m) => {
            let quote = m.quote.as_ref();
            let audio = audio_info(&m.raw).unwrap_or_default();
            let (forwarded, mentions) = context_of_raw(&m.raw);
            let inserted = conn.execute(
                "INSERT INTO messages (chat, id, sender, from_me, ts, kind, body, file_name,
                    mime, push_name, quote_id, quote_participant, quote_text, quote_kind,
                    status, raw, buttons, seconds, waveform, voice, forwarded, mentions)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                    ?18, ?19, ?20, ?21, ?22)
                 ON CONFLICT (chat, id) DO NOTHING",
                params![
                    m.chat,
                    m.id,
                    m.sender,
                    m.from_me,
                    m.ts,
                    m.kind.as_str(),
                    m.body,
                    m.file_name,
                    m.mime,
                    m.push_name,
                    quote.map_or("", |q| q.id.as_str()),
                    quote.map_or("", |q| q.participant.as_str()),
                    quote.map_or("", |q| q.text.as_str()),
                    quote.map_or(MessageKind::Text, |q| q.kind).as_str(),
                    status_rank(m.status),
                    m.raw.to_string(),
                    json!(m.buttons).to_string(),
                    audio.seconds,
                    audio.waveform,
                    audio.voice,
                    forwarded,
                    json!(mentions).to_string(),
                ],
            )? > 0;
            if !inserted {
                // Our own pending send echoed back by the server.
                conn.execute(
                    "UPDATE messages SET status = MAX(status, ?3) WHERE chat = ?1 AND id = ?2",
                    params![m.chat, m.id, status_rank(m.status)],
                )?;
                adopt_media_proto(conn, m)?;
                return Ok(());
            }
            conn.execute(
                "INSERT INTO chats (jid, ts) VALUES (?1, ?2)
                 ON CONFLICT (jid) DO UPDATE SET ts = MAX(chats.ts, excluded.ts)",
                params![m.chat, m.ts],
            )?;
            if !m.push_name.is_empty() && !m.from_me && !m.sender.is_empty() {
                upsert_push_name(conn, &m.sender, &m.push_name)?;
            }
            if live {
                out.fresh += 1;
                if m.from_me {
                    // Answered from another device.
                    conn.execute("UPDATE chats SET unread = 0 WHERE jid = ?", [&m.chat])?;
                } else {
                    conn.execute(
                        "UPDATE chats SET unread = unread + 1 WHERE jid = ?",
                        [&m.chat],
                    )?;
                    out.incoming.push(m.clone());
                }
            }
            refresh_preview(conn, &m.chat)?;
            out.touch(&m.chat);
        }
        Change::PollUpdate { chat, poll } => {
            let voted = (chat.clone(), poll.clone());
            if live && !out.polls.contains(&voted) {
                out.polls.push(voted);
            }
        }
        Change::Reaction {
            chat,
            target,
            sender,
            emoji,
        } => {
            if emoji.is_empty() {
                conn.execute(
                    "DELETE FROM reactions WHERE chat = ?1 AND target = ?2 AND sender = ?3",
                    params![chat, target, sender],
                )?;
            } else {
                conn.execute(
                    "INSERT INTO reactions (chat, target, sender, emoji) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT (chat, target, sender) DO UPDATE SET emoji = excluded.emoji",
                    params![chat, target, sender, emoji],
                )?;
            }
            out.touch(chat);
        }
        Change::Edit { chat, target, body } => {
            // An edit that arrives after the message was deleted is void.
            conn.execute(
                "UPDATE messages SET body = ?3, edited = 1
                 WHERE chat = ?1 AND id = ?2 AND revoked = 0",
                params![chat, target, body],
            )?;
            refresh_preview(conn, chat)?;
            out.touch(chat);
        }
        Change::Revoke { chat, target } => {
            conn.execute(
                "UPDATE messages SET body = '', revoked = 1, raw = 'null'
                 WHERE chat = ?1 AND id = ?2",
                params![chat, target],
            )?;
            for sql in [
                "DELETE FROM reactions WHERE chat = ?1 AND target = ?2",
                "DELETE FROM poll_votes WHERE chat = ?1 AND poll = ?2",
            ] {
                conn.execute(sql, params![chat, target])?;
            }
            refresh_preview(conn, chat)?;
            out.touch(chat);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evolution::model::{HistoryChat, QuoteRef};

    const CHAT: &str = "5511@s.whatsapp.net";

    /// `SCHEMA` as released in 0.1.0-rc.1 (`user_version` 1), copied verbatim.
    const RELEASED_V1_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS chats (
    jid TEXT PRIMARY KEY,
    name TEXT NOT NULL DEFAULT '',
    ts INTEGER NOT NULL DEFAULT 0,
    unread INTEGER NOT NULL DEFAULT 0,
    preview TEXT NOT NULL DEFAULT '',
    preview_kind TEXT NOT NULL DEFAULT 'text',
    preview_from_me INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS messages (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    chat TEXT NOT NULL,
    id TEXT NOT NULL,
    sender TEXT NOT NULL DEFAULT '',
    from_me INTEGER NOT NULL DEFAULT 0,
    ts INTEGER NOT NULL DEFAULT 0,
    kind TEXT NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    file_name TEXT NOT NULL DEFAULT '',
    mime TEXT NOT NULL DEFAULT '',
    push_name TEXT NOT NULL DEFAULT '',
    quote_id TEXT NOT NULL DEFAULT '',
    quote_participant TEXT NOT NULL DEFAULT '',
    quote_text TEXT NOT NULL DEFAULT '',
    status INTEGER NOT NULL DEFAULT 3,
    edited INTEGER NOT NULL DEFAULT 0,
    revoked INTEGER NOT NULL DEFAULT 0,
    raw TEXT NOT NULL DEFAULT 'null',
    media_file TEXT NOT NULL DEFAULT '',
    UNIQUE (chat, id)
);
CREATE INDEX IF NOT EXISTS messages_by_time ON messages (chat, ts, seq);
CREATE TABLE IF NOT EXISTS reactions (
    chat TEXT NOT NULL,
    target TEXT NOT NULL,
    sender TEXT NOT NULL,
    emoji TEXT NOT NULL,
    PRIMARY KEY (chat, target, sender)
);
CREATE TABLE IF NOT EXISTS contacts (
    jid TEXT PRIMARY KEY,
    name TEXT NOT NULL DEFAULT '',
    push_name TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

    /// `SCHEMA` as released in 0.1.0-rc.2 and 0.1.0-rc.3 (`user_version` 2).
    const RELEASED_V2_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS chats (
    jid TEXT PRIMARY KEY,
    name TEXT NOT NULL DEFAULT '',
    ts INTEGER NOT NULL DEFAULT 0,
    unread INTEGER NOT NULL DEFAULT 0,
    preview TEXT NOT NULL DEFAULT '',
    preview_kind TEXT NOT NULL DEFAULT 'text',
    preview_from_me INTEGER NOT NULL DEFAULT 0,
    archived INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS messages (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    chat TEXT NOT NULL,
    id TEXT NOT NULL,
    sender TEXT NOT NULL DEFAULT '',
    from_me INTEGER NOT NULL DEFAULT 0,
    ts INTEGER NOT NULL DEFAULT 0,
    kind TEXT NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    file_name TEXT NOT NULL DEFAULT '',
    mime TEXT NOT NULL DEFAULT '',
    push_name TEXT NOT NULL DEFAULT '',
    quote_id TEXT NOT NULL DEFAULT '',
    quote_participant TEXT NOT NULL DEFAULT '',
    quote_text TEXT NOT NULL DEFAULT '',
    status INTEGER NOT NULL DEFAULT 3,
    edited INTEGER NOT NULL DEFAULT 0,
    revoked INTEGER NOT NULL DEFAULT 0,
    raw TEXT NOT NULL DEFAULT 'null',
    media_file TEXT NOT NULL DEFAULT '',
    UNIQUE (chat, id)
);
CREATE INDEX IF NOT EXISTS messages_by_time ON messages (chat, ts, seq);
CREATE TABLE IF NOT EXISTS reactions (
    chat TEXT NOT NULL,
    target TEXT NOT NULL,
    sender TEXT NOT NULL,
    emoji TEXT NOT NULL,
    PRIMARY KEY (chat, target, sender)
);
CREATE TABLE IF NOT EXISTS contacts (
    jid TEXT PRIMARY KEY,
    name TEXT NOT NULL DEFAULT '',
    push_name TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

    /// Store reply `R` in `CHAT`, quoting the document `a.pdf` the way the
    /// columns of every schema before `quote_kind` kept it.
    fn insert_quoted_document_reply(conn: &Connection) {
        let raw = json!({"extendedTextMessage": {"text": "yes", "contextInfo": {
            "stanzaID": "Q", "participant": CHAT,
            "quotedMessage": {"documentMessage": {"fileName": "a.pdf"}}}}});
        conn.execute(
            "INSERT INTO messages (chat, id, kind, body, quote_id, quote_participant, raw)
             VALUES (?1, 'R', 'text', 'yes', 'Q', ?1, ?2)",
            params![CHAT, raw.to_string()],
        )
        .unwrap();
    }

    fn assert_quotes_document(store: &ChatStore) {
        let quote = store.messages(CHAT, None, 10).unwrap()[0]
            .quote
            .clone()
            .unwrap();
        assert_eq!(
            (quote.kind, quote.text.as_str()),
            (MessageKind::Document, "a.pdf")
        );
    }

    fn message(id: &str, ts: i64, from_me: bool, body: &str) -> Message {
        Message {
            id: id.into(),
            chat: CHAT.into(),
            sender: if from_me { String::new() } else { CHAT.into() },
            from_me,
            ts,
            kind: MessageKind::Text,
            body: body.into(),
            file_name: String::new(),
            mime: String::new(),
            buttons: Vec::new(),
            push_name: "Ana".into(),
            quote: None,
            status: if from_me {
                Status::Pending
            } else {
                Status::Sent
            },
            raw: json!({"conversation": body}),
        }
    }

    #[test]
    fn duplicates_are_ignored_and_unread_counts_live_messages() {
        let store = ChatStore::in_memory().unwrap();
        let first = store
            .apply(
                &[Change::New(message("A", 10, false, "oi"))],
                true,
                Some("5"),
            )
            .unwrap();
        assert_eq!(first.incoming.len(), 1);
        let replay = store
            .apply(
                &[Change::New(message("A", 10, false, "oi"))],
                true,
                Some("6"),
            )
            .unwrap();
        assert!(replay.incoming.is_empty());
        assert_eq!(store.cursor().unwrap(), "6");
        assert_eq!(store.unread_chats().unwrap(), 1);
        let chats = store.chats().unwrap();
        assert_eq!(chats[0].name, "Ana");
        assert_eq!(chats[0].preview, "oi");
        assert_eq!(store.mark_read(CHAT).unwrap(), vec!["A".to_owned()]);
        assert_eq!(store.unread_chats().unwrap(), 0);
    }

    #[test]
    fn journal_pages_apply_in_order_with_their_cursor() {
        let store = ChatStore::in_memory().unwrap();
        let mut ours = message("M", 10, true, "hi");
        ours.status = Status::Sent;
        let receipt = |read_self: bool, status: Status| Receipt {
            chat: CHAT.into(),
            ids: vec!["M".into()],
            read_self,
            status,
        };
        let events = [
            Event::Changes(vec![Change::New(ours)]),
            Event::Receipt(receipt(false, Status::Read)),
            Event::Changes(vec![Change::New(message("N", 11, false, "yo"))]),
            Event::Receipt(receipt(true, Status::Read)),
        ];
        let applied = store.apply_journal(&events, Some("9")).unwrap();
        assert_eq!(applied.chats, vec![CHAT.to_owned()]);
        assert_eq!(
            store.message(CHAT, "M").unwrap().unwrap().status,
            Status::Read
        );
        assert_eq!(store.unread_chats().unwrap(), 0);
        assert_eq!(store.cursor().unwrap(), "9");
    }

    #[test]
    fn journal_reads_count_only_messages_the_socket_missed() {
        let store = ChatStore::in_memory().unwrap();
        let live = store
            .apply(&[Change::New(message("A", 10, false, "oi"))], true, None)
            .unwrap();
        assert_eq!(live.fresh, 1);
        let mut ours = message("B", 11, true, "from the phone");
        ours.status = Status::Sent;
        let history = History {
            chats: vec![HistoryChat {
                jid: CHAT.into(),
                name: String::new(),
                unread: 0,
                ts: 5,
                messages: vec![Change::New(message("H", 5, false, "old"))],
            }],
            ..Default::default()
        };
        let events = [
            Event::Changes(vec![Change::New(message("A", 10, false, "oi"))]),
            Event::Changes(vec![Change::New(ours)]),
            Event::History(history),
            Event::Changes(vec![Change::New(message("C", 12, false, "missed"))]),
        ];
        let applied = store.apply_journal(&events, Some("4")).unwrap();
        assert_eq!(applied.fresh, 2);
        let replay = store.apply_journal(&events, Some("4")).unwrap();
        assert_eq!(replay.fresh, 0);
    }

    #[test]
    fn only_a_new_push_name_counts_as_a_change() {
        let store = ChatStore::in_memory().unwrap();
        let name = |name: &str| Event::PushName {
            jid: CHAT.into(),
            name: name.into(),
        };
        assert!(store.apply_journal(&[name("Ana")], None).unwrap().names);
        assert!(!store.apply_journal(&[name("Ana")], None).unwrap().names);
        assert!(!store.set_push_name(CHAT, "Ana").unwrap());
        assert!(store.set_push_name(CHAT, "Ana B").unwrap());
    }

    #[test]
    fn direct_receipts_naming_the_lid_reach_the_phone_chat() {
        let store = ChatStore::in_memory().unwrap();
        let mut ours = message("M", 10, true, "hi");
        ours.status = Status::Sent;
        store.apply(&[Change::New(ours)], true, None).unwrap();
        store
            .apply(&[Change::New(message("N", 11, false, "yo"))], true, None)
            .unwrap();
        let receipt = |ids: &[&str], read_self: bool, chat: &str| Receipt {
            chat: chat.into(),
            ids: ids.iter().map(|i| (*i).into()).collect(),
            read_self,
            status: Status::Delivered,
        };
        let changed = store
            .apply_receipt(&receipt(&["M"], false, "77@lid"))
            .unwrap();
        assert_eq!(changed.as_deref(), Some(CHAT));
        assert_eq!(
            store.message(CHAT, "M").unwrap().unwrap().status,
            Status::Delivered
        );
        // Read on another device, reported under the LID.
        assert_eq!(store.unread_chats().unwrap(), 1);
        let changed = store
            .apply_receipt(&receipt(&["N"], true, "77@lid"))
            .unwrap();
        assert_eq!(changed.as_deref(), Some(CHAT));
        assert_eq!(store.unread_chats().unwrap(), 0);
        // Group receipts never match by ID alone.
        assert_eq!(
            store
                .apply_receipt(&receipt(&["M"], false, "1@g.us"))
                .unwrap(),
            None
        );
    }

    #[test]
    fn own_sends_echoed_under_an_unknown_lid_stay_in_the_phone_chat() {
        const LID: &str = "77@lid";
        let store = ChatStore::in_memory().unwrap();
        store
            .apply(&[Change::New(message("M", 10, true, "hi"))], true, None)
            .unwrap();
        // The server sent to the LID WhatsApp resolved for the number.
        let echo = |id: &str, chat: &str| Message {
            chat: chat.into(),
            sender: "5521:83@s.whatsapp.net".into(),
            status: Status::Sent,
            ..message(id, 11, true, "hi")
        };
        let applied = store
            .apply(&[Change::New(echo("M", LID))], true, None)
            .unwrap();
        assert_eq!(applied.chats, [CHAT]);
        assert_eq!(store.canonical(LID).unwrap(), CHAT);
        let chats = store.chats().unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].preview_status, Some(Status::Sent));
        // Receipts naming the LID reach the phone chat's copy.
        let read = Receipt {
            chat: LID.into(),
            ids: vec!["M".into()],
            read_self: false,
            status: Status::Read,
        };
        assert_eq!(store.apply_receipt(&read).unwrap().as_deref(), Some(CHAT));
        assert_eq!(
            store.message(CHAT, "M").unwrap().unwrap().status,
            Status::Read
        );
        // An echo with no copy in a phone chat proves nothing.
        store
            .apply(&[Change::New(echo("X", "88@lid"))], true, None)
            .unwrap();
        assert_eq!(store.canonical("88@lid").unwrap(), "88@lid");
        assert_eq!(store.chats().unwrap().len(), 2);
    }

    #[test]
    fn live_aliases_merge_the_lid_chat() {
        const LID: &str = "77@lid";
        let store = ChatStore::in_memory().unwrap();
        let on_lid = Message {
            chat: LID.into(),
            sender: LID.into(),
            ..message("A", 10, false, "older")
        };
        store
            .apply(&[Change::New(message("B", 20, false, "new"))], true, None)
            .unwrap();
        store.apply(&[Change::New(on_lid)], true, None).unwrap();
        assert_eq!(store.chats().unwrap().len(), 2);
        let alias = Change::Alias {
            lid: LID.into(),
            pn: CHAT.into(),
        };
        let applied = store
            .apply(std::slice::from_ref(&alias), true, None)
            .unwrap();
        assert_eq!(applied.chats, [CHAT]);
        let chats = store.chats().unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(store.messages(CHAT, None, 10).unwrap().len(), 2);
        // Known already: nothing changes.
        assert!(store.apply(&[alias], true, None).unwrap().chats.is_empty());
    }

    #[test]
    fn version_6_stores_merge_echoes_kept_under_a_lid() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chats.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(SCHEMA).unwrap();
            for (chat, id, sender, from_me, ts, status) in [
                (CHAT, "M", "", true, 10, 3),
                (CHAT, "N", CHAT, false, 12, 3),
                ("77@lid", "M", "5521:83@s.whatsapp.net", true, 11, 5),
                ("88@lid", "X", "5521:83@s.whatsapp.net", true, 5, 4),
            ] {
                conn.execute(
                    "INSERT INTO messages (chat, id, sender, from_me, ts, kind, body, status)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'text', ?2, ?6)",
                    params![chat, id, sender, from_me, ts, status],
                )
                .unwrap();
            }
            for (jid, ts) in [(CHAT, 12), ("77@lid", 11), ("88@lid", 5)] {
                conn.execute(
                    "INSERT INTO chats (jid, ts) VALUES (?1, ?2)",
                    params![jid, ts],
                )
                .unwrap();
            }
            conn.pragma_update(None, "user_version", 6).unwrap();
        }
        let store = ChatStore::open(&path).unwrap();
        let chats: Vec<_> = store.chats().unwrap().into_iter().map(|c| c.jid).collect();
        assert_eq!(chats, [CHAT, "88@lid"]);
        assert_eq!(store.canonical("77@lid").unwrap(), CHAT);
        assert_eq!(
            store.message(CHAT, "M").unwrap().unwrap().status,
            Status::Read
        );
        assert_eq!(store.messages(CHAT, None, 10).unwrap().len(), 2);
        drop(store);
        // Opening again keeps the merge and the version.
        let store = ChatStore::open(&path).unwrap();
        assert_eq!(store.chats().unwrap().len(), 2);
    }

    #[test]
    fn version_8_stores_move_broadcast_lists_to_their_senders() {
        const LIST: &str = "1792318046@broadcast";
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chats.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(SCHEMA).unwrap();
            for (chat, id, sender, from_me, ts) in [
                (CHAT, "A", CHAT, false, 10),
                (LIST, "B", CHAT, false, 20),
                // Our own send to a list of ours.
                (LIST, "O", "5521@s.whatsapp.net", true, 25),
                (LIST, "D", CHAT, false, 30),
            ] {
                conn.execute(
                    "INSERT INTO messages (chat, id, sender, from_me, ts, kind, body)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'text', ?2)",
                    params![chat, id, sender, from_me, ts],
                )
                .unwrap();
            }
            conn.execute(
                "INSERT INTO reactions VALUES (?1, 'B', '5521@s.whatsapp.net', '👍')",
                [LIST],
            )
            .unwrap();
            for (jid, ts, unread) in [(CHAT, 10, 1), (LIST, 30, 2)] {
                conn.execute(
                    "INSERT INTO chats (jid, ts, unread) VALUES (?1, ?2, ?3)",
                    params![jid, ts, unread],
                )
                .unwrap();
            }
            conn.pragma_update(None, "user_version", 8).unwrap();
        }
        let store = ChatStore::open(&path).unwrap();
        let chats = store.chats().unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(
            (chats[0].jid.as_str(), chats[0].ts, chats[0].unread),
            (CHAT, 30, 3)
        );
        assert_eq!(chats[0].preview, "D");
        let moved: Vec<_> = store
            .messages(CHAT, None, 10)
            .unwrap()
            .into_iter()
            .map(|m| (m.id, m.reactions.len()))
            .collect();
        assert_eq!(
            moved,
            [
                ("A".to_owned(), 0),
                ("B".to_owned(), 1),
                ("D".to_owned(), 0)
            ]
        );
        assert!(store.messages(LIST, None, 10).unwrap().is_empty());
        drop(store);
        // Opening again keeps the merge and the version.
        let store = ChatStore::open(&path).unwrap();
        assert_eq!(store.chats().unwrap().len(), 1);
    }

    #[test]
    fn device_jids_find_names_lids_and_our_own_quotes() {
        let store = ChatStore::in_memory().unwrap();
        store.bind(BIND_OWNER, "5521", &[]).unwrap();
        store
            .apply(
                &[Change::Alias {
                    lid: "11@lid".into(),
                    pn: CHAT.into(),
                }],
                true,
                None,
            )
            .unwrap();
        store.set_push_name("11:3@lid", "Ana Paula").unwrap();
        assert_eq!(store.display_name(CHAT).unwrap(), "Ana Paula");
        assert_eq!(store.canonical("11:7@lid").unwrap(), CHAT);
        // A reply to a message we sent from another device.
        let mut reply = message("R", 20, false, "ok");
        reply.quote = Some(QuoteRef {
            id: "gone".into(),
            participant: "5521:12@s.whatsapp.net".into(),
            kind: MessageKind::Text,
            text: "oi".into(),
        });
        store.apply(&[Change::New(reply)], false, None).unwrap();
        let shown = store.messages(CHAT, None, 10).unwrap();
        assert!(shown[0].quote.as_ref().unwrap().from_me);
    }

    #[test]
    fn version_7_stores_drop_the_device_of_senders_and_push_names() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chats.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(SCHEMA).unwrap();
            for (id, sender) in [("A", "5531:2@s.whatsapp.net"), ("B", "5531@s.whatsapp.net")] {
                conn.execute(
                    "INSERT INTO messages (chat, id, sender, kind) VALUES ('1@g.us', ?1, ?2, 'text')",
                    params![id, sender],
                )
                .unwrap();
            }
            conn.execute(
                "INSERT INTO reactions VALUES ('1@g.us', 'A', '5531:2@s.whatsapp.net', '👍')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO contacts (jid, push_name) VALUES ('5531:2@s.whatsapp.net', 'Bia')",
                [],
            )
            .unwrap();
            conn.pragma_update(None, "user_version", 7).unwrap();
        }
        let store = ChatStore::open(&path).unwrap();
        let senders: Vec<_> = store
            .messages("1@g.us", None, 10)
            .unwrap()
            .into_iter()
            .map(|m| (m.sender, m.sender_name, m.reactions.len()))
            .collect();
        assert_eq!(
            senders,
            [
                ("5531@s.whatsapp.net".to_owned(), "Bia".to_owned(), 1),
                ("5531@s.whatsapp.net".to_owned(), "Bia".to_owned(), 0)
            ]
        );
    }

    #[test]
    fn a_send_echoed_before_its_confirmation_keeps_the_media_cache() {
        let store = ChatStore::in_memory().unwrap();
        store
            .apply(&[Change::New(message("L", 10, true, "foto"))], true, None)
            .unwrap();
        store.set_media_file(CHAT, "L", "abc.bin").unwrap();
        let mut echo = message("S", 11, true, "foto");
        echo.status = Status::Sent;
        store.apply(&[Change::New(echo)], true, None).unwrap();
        store.confirm_sent(CHAT, "L", "S").unwrap();
        let ids: Vec<_> = store
            .messages(CHAT, None, 10)
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids, ["S"]);
        assert_eq!(store.media(CHAT, "S").unwrap().unwrap().1, "abc.bin");
    }

    #[test]
    fn only_unsent_messages_of_ours_are_discarded() {
        let store = ChatStore::in_memory().unwrap();
        store
            .apply(
                &[
                    Change::New(message("in", 9, false, "oi")),
                    Change::New(message("L", 10, true, "foto")),
                ],
                true,
                None,
            )
            .unwrap();
        store.set_media_file(CHAT, "L", "abc.bin").unwrap();
        // Still pending, then received: neither is ours to drop.
        assert_eq!(store.discard(CHAT, "L").unwrap(), None);
        assert_eq!(store.discard(CHAT, "in").unwrap(), None);
        store.set_status(CHAT, "L", Status::Failed).unwrap();
        assert_eq!(
            store.discard(CHAT, "L").unwrap().as_deref(),
            Some("abc.bin")
        );
        let ids: Vec<_> = store
            .messages(CHAT, None, 10)
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids, ["in"]);
        assert_eq!(store.chats().unwrap()[0].preview, "oi");
    }

    #[test]
    fn a_merged_lid_chat_is_read_and_written_under_the_phone_jid() {
        let store = ChatStore::in_memory().unwrap();
        let mut pending = message("L", 10, true, "oi");
        pending.chat = "77@lid".into();
        store.apply(&[Change::New(pending)], true, None).unwrap();
        store
            .apply(
                &[Change::Alias {
                    lid: "77@lid".into(),
                    pn: CHAT.into(),
                }],
                true,
                None,
            )
            .unwrap();
        // A send still in flight confirms under the LID the UI had open.
        store.confirm_sent("77@lid", "L", "S").unwrap();
        let shown = store.messages("77@lid", None, 10).unwrap();
        assert_eq!(shown.len(), 1);
        assert_eq!((shown[0].id.as_str(), shown[0].chat.as_str()), ("S", CHAT));
        assert_eq!(shown[0].status, Status::Sent);
        assert!(store.message("77@lid", "S").unwrap().is_some());
    }

    #[test]
    fn notes_to_yourself_show_as_read_once_sent() {
        let store = ChatStore::in_memory().unwrap();
        store.bind(BIND_OWNER, "5511", &[]).unwrap();
        let mut sent = message("S", 10, true, "note");
        sent.status = Status::Sent;
        let pending = message("P", 11, true, "later");
        store
            .apply(&[Change::New(sent), Change::New(pending)], true, None)
            .unwrap();
        let statuses: Vec<_> = store
            .messages(CHAT, None, 10)
            .unwrap()
            .iter()
            .map(|m| m.status)
            .collect();
        assert_eq!(statuses, [Status::Read, Status::Pending]);
        // Another chat keeps the real status.
        store.bind(BIND_OWNER, "5599", &[]).unwrap();
        let mut other = message("O", 12, true, "hi");
        other.status = Status::Sent;
        store.apply(&[Change::New(other)], true, None).unwrap();
        assert_eq!(
            store.messages(CHAT, None, 10).unwrap()[0].status,
            Status::Sent
        );
    }

    #[test]
    fn chat_list_carries_the_status_of_our_newest_message() {
        let store = ChatStore::in_memory().unwrap();
        store.bind(BIND_OWNER, "5511", &[]).unwrap();
        let mut sent = message("S", 10, true, "note");
        sent.status = Status::Delivered;
        store.apply(&[Change::New(sent)], true, None).unwrap();
        let chat = &store.chats().unwrap()[0];
        assert!(chat.own);
        assert_eq!(chat.preview_status, Some(Status::Read));
        store
            .apply(&[Change::New(message("R", 11, false, "oi"))], true, None)
            .unwrap();
        assert_eq!(store.chats().unwrap()[0].preview_status, None);
        store.bind(BIND_OWNER, "5599", &[]).unwrap();
        let mut ours = message("O", 12, true, "hi");
        ours.status = Status::Delivered;
        store.apply(&[Change::New(ours)], true, None).unwrap();
        let chat = &store.chats().unwrap()[0];
        assert!(!chat.own);
        assert_eq!(chat.preview_status, Some(Status::Delivered));
    }

    #[test]
    fn rebinding_clears_another_identity() {
        let store = ChatStore::in_memory().unwrap();
        assert!(!store.bind("bind:server", "a|1", &[]).unwrap());
        assert!(!store.bind("bind:owner", "5511", &["bind:server"]).unwrap());
        store
            .apply(
                &[Change::New(message("A", 10, false, "oi"))],
                true,
                Some("7"),
            )
            .unwrap();
        assert!(!store.bind("bind:owner", "5511", &["bind:server"]).unwrap());
        assert_eq!(store.cursor().unwrap(), "7");
        assert!(store.bind("bind:owner", "5522", &["bind:server"]).unwrap());
        assert!(store.chats().unwrap().is_empty());
        assert_eq!(store.cursor().unwrap(), "");
        assert_eq!(store.meta("bind:server").unwrap().as_deref(), Some("a|1"));
        assert!(store.bind("bind:server", "b|2", &[]).unwrap());
        assert_eq!(store.meta("bind:owner").unwrap(), None);
    }

    #[test]
    fn outbox_messages_follow_the_server() {
        let store = ChatStore::in_memory().unwrap();
        store
            .apply(
                &[Change::New(message("LOCAL", 10, true, "hi"))],
                false,
                None,
            )
            .unwrap();
        store.confirm_sent(CHAT, "LOCAL", "SERVER").unwrap();
        let echo = Message {
            status: Status::Sent,
            ..message("SERVER", 10, true, "hi")
        };
        store.apply(&[Change::New(echo)], true, None).unwrap();
        store
            .apply_receipt(&Receipt {
                chat: CHAT.into(),
                ids: vec!["SERVER".into()],
                read_self: false,
                status: Status::Read,
            })
            .unwrap();
        store
            .apply_receipt(&Receipt {
                chat: CHAT.into(),
                ids: vec!["SERVER".into()],
                read_self: false,
                status: Status::Delivered,
            })
            .unwrap();
        let list = store.messages(CHAT, None, 50).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(
            (list[0].id.as_str(), list[0].status),
            ("SERVER", Status::Read)
        );
        // A late HTTP failure must not downgrade a confirmed message.
        assert!(!store.set_status(CHAT, "SERVER", Status::Unknown).unwrap());
        assert_eq!(
            store.message(CHAT, "SERVER").unwrap().unwrap().status,
            Status::Read
        );
    }

    #[test]
    fn archived_chats_are_listed_and_left_out_of_unread() {
        let store = ChatStore::in_memory().unwrap();
        store
            .apply(&[Change::New(message("A", 10, false, "oi"))], true, None)
            .unwrap();
        assert_eq!(store.unread_chats().unwrap(), 1);
        let archive = |jid: &str, phone: Option<&str>| ArchivedChat {
            jid: jid.into(),
            phone_jid: phone.map(Into::into),
        };
        // The LID resolves to the known phone chat; the group has no messages.
        let set = [archive("9@lid", Some(CHAT)), archive("1@g.us", None)];
        assert!(store.set_archived(&set).unwrap());
        assert!(!store.set_archived(&set).unwrap());
        assert_eq!(store.unread_chats().unwrap(), 0);
        let chats = store.chats().unwrap();
        let archived: Vec<_> = chats
            .iter()
            .filter(|c| c.archived)
            .map(|c| c.jid.as_str())
            .collect();
        assert_eq!(archived, [CHAT, "1@g.us"]);
        assert!(store.set_archived(&[]).unwrap());
        assert_eq!(store.chats().unwrap().len(), 1);
        assert_eq!(store.unread_chats().unwrap(), 1);
    }

    #[test]
    fn reactions_edits_revokes_and_pages() {
        let store = ChatStore::in_memory().unwrap();
        let changes: Vec<Change> = (0..5)
            .map(|i| Change::New(message(&format!("M{i}"), 100 + i, false, "x")))
            .collect();
        store.apply(&changes, false, None).unwrap();
        store
            .apply(
                &[
                    Change::Reaction {
                        chat: CHAT.into(),
                        target: "M4".into(),
                        sender: String::new(),
                        emoji: "❤".into(),
                    },
                    Change::Edit {
                        chat: CHAT.into(),
                        target: "M4".into(),
                        body: "edited".into(),
                    },
                    Change::Revoke {
                        chat: CHAT.into(),
                        target: "M3".into(),
                    },
                ],
                true,
                None,
            )
            .unwrap();
        let page = store.messages(CHAT, None, 2).unwrap();
        assert_eq!(
            page.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["M3", "M4"]
        );
        assert!(page[0].revoked && page[0].body.is_empty());
        assert!(page[1].edited && page[1].reactions[0].mine);
        assert_eq!(store.chats().unwrap()[0].preview, "edited");
        let anchor = MessageAnchor {
            ts: page[0].ts,
            seq: page[0].seq,
        };
        let older = store.messages(CHAT, Some(anchor), 10).unwrap();
        assert_eq!(older.len(), 3);
        // The anchor's message going away does not end the history.
        store
            .conn
            .lock()
            .unwrap()
            .execute("DELETE FROM messages WHERE seq = ?", [page[0].seq])
            .unwrap();
        assert_eq!(store.messages(CHAT, Some(anchor), 10).unwrap().len(), 3);
        let anchor = store.oldest_anchor(CHAT).unwrap().unwrap();
        assert_eq!(anchor["ID"], "M0");
        assert_eq!(anchor["IsGroup"], false);
    }

    #[test]
    fn history_sets_names_and_unread() {
        let store = ChatStore::in_memory().unwrap();
        let history = History {
            chats: vec![HistoryChat {
                jid: "120@g.us".into(),
                name: "Family".into(),
                unread: 3,
                ts: 50,
                messages: vec![Change::New(Message {
                    chat: "120@g.us".into(),
                    sender: "552@s.whatsapp.net".into(),
                    ..message("H", 50, false, "old")
                })],
            }],
            push_names: vec![("552@s.whatsapp.net".into(), "Bia".into())],
            ..Default::default()
        };
        let applied = store.apply_history(&history).unwrap();
        assert!(applied.incoming.is_empty());
        let chats = store.chats().unwrap();
        assert_eq!((chats[0].name.as_str(), chats[0].unread), ("Family", 3));
        let list = store.messages("120@g.us", None, 10).unwrap();
        assert_eq!(list[0].sender_name, "Bia");
        assert_eq!(store.display_name("5599@s.whatsapp.net").unwrap(), "+5599");
    }

    #[test]
    fn a_learned_lid_merges_its_chat_into_the_phone_chat() {
        const LID: &str = "77@lid";
        let store = ChatStore::in_memory().unwrap();
        let on_lid = |id: &str, ts: i64| {
            Change::New(Message {
                chat: LID.into(),
                sender: LID.into(),
                ..message(id, ts, false, "older")
            })
        };
        store
            .apply(&[Change::New(message("A", 30, false, "new"))], true, None)
            .unwrap();
        // Older messages loaded from the phone, named by the LID: a second chat.
        store
            .apply(&[on_lid("B", 10), on_lid("A", 30)], false, None)
            .unwrap();
        assert_eq!(store.chats().unwrap().len(), 2);

        let history = History {
            chats: vec![HistoryChat {
                jid: LID.into(),
                unread: 5,
                ts: 10,
                messages: vec![on_lid("C", 5)],
                ..Default::default()
            }],
            lid_map: vec![(LID.into(), CHAT.into())],
            on_demand: true,
            ..Default::default()
        };
        let applied = store.apply_history(&history).unwrap();
        assert_eq!(applied.chats, [CHAT]);
        let chats = store.chats().unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!((chats[0].jid.as_str(), chats[0].unread), (CHAT, 1));
        assert_eq!(chats[0].preview, "new");
        let ids: Vec<_> = store
            .messages(CHAT, None, 10)
            .unwrap()
            .into_iter()
            .map(|m| (m.id, m.sender))
            .collect();
        let sender = String::from(CHAT);
        assert_eq!(
            ids,
            [
                ("C".into(), sender.clone()),
                ("B".into(), sender.clone()),
                ("A".into(), sender)
            ]
        );

        // Later events naming the LID reach the phone chat.
        store.apply(&[on_lid("D", 40)], true, None).unwrap();
        assert_eq!(store.chats().unwrap().len(), 1);
        assert_eq!(store.canonical(LID).unwrap(), CHAT);
        assert_eq!(store.canonical("88@lid").unwrap(), "88@lid");
    }

    #[test]
    fn archived_lids_teach_their_phone_jid() {
        const LID: &str = "9@lid";
        let store = ChatStore::in_memory().unwrap();
        store
            .apply(
                &[Change::New(Message {
                    chat: LID.into(),
                    sender: LID.into(),
                    ..message("A", 10, false, "oi")
                })],
                false,
                None,
            )
            .unwrap();
        let set = [ArchivedChat {
            jid: LID.into(),
            phone_jid: Some(CHAT.into()),
        }];
        assert!(store.set_archived(&set).unwrap());
        let chats = store.chats().unwrap();
        assert_eq!(chats.len(), 1);
        assert!(chats[0].archived);
        assert_eq!(chats[0].jid, CHAT);
    }

    #[test]
    fn version_1_stores_open_and_keep_their_chats() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chats.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(RELEASED_V1_SCHEMA).unwrap();
            conn.execute(
                "INSERT INTO chats (jid, ts) VALUES (?1, 5), ('77@lid', 1)",
                [CHAT],
            )
            .unwrap();
            insert_quoted_document_reply(&conn);
            conn.execute_batch(
                "INSERT INTO meta (key, value) VALUES ('journal_cursor', '996');
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }
        let store = ChatStore::open(&path).unwrap();
        let chats = store.chats().unwrap();
        let chat = chats.iter().find(|c| c.jid == CHAT).expect("chat kept");
        assert!(!chat.archived);
        assert_quotes_document(&store);
        assert_eq!(store.cursor().unwrap(), "");
        let version: i64 = store
            .conn
            .lock()
            .unwrap()
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 11);
    }

    #[test]
    fn an_interrupted_version_1_migration_runs_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chats.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(RELEASED_V1_SCHEMA).unwrap();
            conn.execute("INSERT INTO chats (jid, ts) VALUES (?1, 5)", [CHAT])
                .unwrap();
            // The column was added before a later step failed.
            conn.execute_batch(
                "ALTER TABLE chats ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }
        let store = ChatStore::open(&path).unwrap();
        assert!(store.chats().unwrap().iter().any(|c| c.jid == CHAT));
    }

    #[test]
    fn older_stores_with_lid_chats_read_the_journal_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chats.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(RELEASED_V2_SCHEMA).unwrap();
            insert_quoted_document_reply(&conn);
            conn.execute_batch(
                "INSERT INTO meta (key, value) VALUES ('journal_cursor', '996');
                 INSERT INTO chats (jid, ts) VALUES ('77@lid', 1);
                 PRAGMA user_version = 2;",
            )
            .unwrap();
        }
        let store = ChatStore::open(&path).unwrap();
        assert_eq!(store.cursor().unwrap(), "");
        assert_quotes_document(&store);
        store.set_meta(CURSOR, "997").unwrap();
        drop(store);
        assert_eq!(ChatStore::open(&path).unwrap().cursor().unwrap(), "997");
    }

    fn reply(id: &str, ts: i64, quote: QuoteRef) -> Message {
        Message {
            quote: Some(quote),
            ..message(id, ts, true, "answer")
        }
    }

    #[test]
    fn quotes_show_the_stored_message_or_the_carried_copy() {
        let store = ChatStore::in_memory().unwrap();
        store.bind(BIND_OWNER, "5599", &[]).unwrap();
        let mut document = message("D", 10, false, "");
        document.kind = MessageKind::Document;
        document.file_name = "a.pdf".into();
        let quote = |id: &str, participant: &str, kind, text: &str| QuoteRef {
            id: id.into(),
            participant: participant.into(),
            kind,
            text: text.into(),
        };
        store
            .apply(
                &[
                    Change::New(document),
                    Change::New(message("T", 11, false, "old")),
                    // Our own reply stored before the quote text was kept.
                    Change::New(reply("R1", 12, quote("D", CHAT, MessageKind::Text, ""))),
                    Change::New(reply("R2", 13, quote("T", CHAT, MessageKind::Text, "old"))),
                    Change::New(reply(
                        "R3",
                        14,
                        quote("X", "5599@s.whatsapp.net", MessageKind::Image, ""),
                    )),
                    Change::New(reply(
                        "R4",
                        15,
                        quote("Y", "77@s.whatsapp.net", MessageKind::Text, "gone"),
                    )),
                    Change::Edit {
                        chat: CHAT.into(),
                        target: "T".into(),
                        body: "new".into(),
                    },
                ],
                true,
                None,
            )
            .unwrap();
        let quotes: Vec<_> = store
            .messages(CHAT, None, 10)
            .unwrap()
            .into_iter()
            .filter_map(|m| m.quote)
            .map(|q| (q.from_me, q.sender_name, q.kind, q.text))
            .collect();
        assert_eq!(
            quotes,
            [
                (false, "Ana".into(), MessageKind::Document, "a.pdf".into()),
                (false, "Ana".into(), MessageKind::Text, "new".into()),
                (true, String::new(), MessageKind::Image, String::new()),
                (false, "+77".into(), MessageKind::Text, "gone".into()),
            ]
        );
    }

    #[test]
    fn version_3_stores_learn_the_kind_of_quoted_messages() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chats.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                &schema_without_buttons().replace("quote_kind TEXT NOT NULL DEFAULT 'text',", ""),
            )
            .unwrap();
            insert_quoted_document_reply(&conn);
            conn.pragma_update(None, "user_version", 3).unwrap();
        }
        let store = ChatStore::open(&path).unwrap();
        assert_quotes_document(&store);
    }

    /// `SCHEMA` before `messages.buttons` (`user_version` 3 and 4).
    fn schema_without_buttons() -> String {
        let column =
            "    -- JSON list of `MessageButton`.\n    buttons TEXT NOT NULL DEFAULT '[]',\n";
        assert!(SCHEMA.contains(column));
        SCHEMA.replace(column, "")
    }

    #[test]
    fn version_4_stores_show_what_they_kept_as_unsupported() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chats.db");
        let album = json!({"albumMessage": {"expectedImageCount": 2}});
        let flow = json!({"name": "cta_url",
            "buttonParamsJSON": json!({"display_text": "Start", "url": "https://wa.me/x"}).to_string()});
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(&schema_without_buttons()).unwrap();
            let rows = [
                ("A", "unsupported", "", album.clone(), "", "text"),
                (
                    "P",
                    "unsupported",
                    "",
                    json!({"associatedChildMessage": {"message": {"imageMessage":
                        {"caption": "beach", "directPath": "/p"}}}}),
                    "",
                    "text",
                ),
                (
                    "R",
                    "text",
                    "nice",
                    json!({"extendedTextMessage": {"text": "nice", "contextInfo": {
                        "stanzaID": "A", "quotedMessage": album}}}),
                    "A",
                    "unsupported",
                ),
                (
                    "X",
                    "unsupported",
                    "",
                    json!({"placeholderMessage": {"type": 0}}),
                    "",
                    "text",
                ),
                (
                    "T",
                    "unsupported",
                    "",
                    json!({"interactiveMessage": {"body": {"text": "Pay faster"},
                        "InteractiveMessage": {"NativeFlowMessage": {"buttons": [flow]}}}}),
                    "",
                    "text",
                ),
            ];
            for (ts, (id, kind, body, raw, quote, quote_kind)) in rows.into_iter().enumerate() {
                conn.execute(
                    "INSERT INTO messages (chat, id, ts, kind, body, raw, quote_id, quote_kind)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        CHAT,
                        id,
                        ts as i64,
                        kind,
                        body,
                        raw.to_string(),
                        quote,
                        quote_kind
                    ],
                )
                .unwrap();
            }
            conn.execute(
                "INSERT INTO chats (jid, ts, preview_kind) VALUES (?1, 4, 'unsupported')",
                [CHAT],
            )
            .unwrap();
            conn.pragma_update(None, "user_version", 4).unwrap();
        }
        let store = ChatStore::open(&path).unwrap();
        let shown: Vec<_> = store
            .messages(CHAT, None, 10)
            .unwrap()
            .into_iter()
            .map(|m| {
                let urls: Vec<_> = m.buttons.into_iter().map(|b| b.url).collect();
                (m.id, m.kind, m.body, urls, m.quote.map(|q| q.kind))
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("P".into(), MessageKind::Image, "beach".into(), vec![], None),
                (
                    "R".into(),
                    MessageKind::Text,
                    "nice".into(),
                    vec![],
                    Some(MessageKind::Image)
                ),
                (
                    "X".into(),
                    MessageKind::Unsupported,
                    "".into(),
                    vec![],
                    None
                ),
                (
                    "T".into(),
                    MessageKind::Text,
                    "Pay faster".into(),
                    vec!["https://wa.me/x".to_owned()],
                    None
                ),
            ]
        );
        let chat = &store.chats().unwrap()[0];
        assert_eq!(
            (chat.preview_kind, chat.preview.as_str()),
            (MessageKind::Text, "Pay faster")
        );
        // The album photo downloads although it was stored wrapped.
        let (raw, _) = store.media(CHAT, "P").unwrap().unwrap();
        assert!(crate::evolution::model::media_message(&raw).is_some());
    }

    /// `SCHEMA` before the audio columns (`user_version` 5).
    fn schema_without_audio_info() -> String {
        let columns = [
            "    -- Audio: duration, WhatsApp waveform bytes and the voice message flag.\n    seconds INTEGER NOT NULL DEFAULT 0,\n    waveform BLOB NOT NULL DEFAULT x'',\n    voice INTEGER NOT NULL DEFAULT 0,\n",
            ",\n    preview_seconds INTEGER NOT NULL DEFAULT 0",
        ];
        columns.iter().fold(SCHEMA.to_owned(), |schema, column| {
            assert!(schema.contains(column));
            schema.replace(column, "")
        })
    }

    fn voice_note(seconds: u32) -> Value {
        json!({"audioMessage": {"PTT": true, "mimetype": "audio/ogg; codecs=opus",
            "seconds": seconds, "waveform": "AAJkMg==", "directPath": "/a"}})
    }

    #[test]
    fn version_5_stores_learn_the_duration_and_waveform_of_audios() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chats.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(&schema_without_audio_info()).unwrap();
            for (ts, (id, kind, raw)) in [
                ("T", "text", json!({"conversation": "hi"})),
                ("V", "audio", voice_note(17)),
            ]
            .into_iter()
            .enumerate()
            {
                conn.execute(
                    "INSERT INTO messages (chat, id, ts, kind, raw) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![CHAT, id, ts as i64, kind, raw.to_string()],
                )
                .unwrap();
            }
            conn.execute(
                "INSERT INTO chats (jid, ts, preview_kind) VALUES (?1, 1, 'audio')",
                [CHAT],
            )
            .unwrap();
            conn.pragma_update(None, "user_version", 5).unwrap();
        }
        let store = ChatStore::open(&path).unwrap();
        let audio: Vec<_> = store
            .messages(CHAT, None, 10)
            .unwrap()
            .into_iter()
            .map(|m| (m.id, m.seconds, m.waveform, m.voice))
            .collect();
        assert_eq!(
            audio,
            [
                ("T".into(), 0, vec![], false),
                ("V".into(), 17, vec![0, 2, 100, 50], true)
            ]
        );
        assert_eq!(store.chats().unwrap()[0].preview_seconds, 17);
        drop(store);
        // Opening again keeps the data and the version.
        let store = ChatStore::open(&path).unwrap();
        assert_eq!(store.messages(CHAT, None, 10).unwrap()[1].seconds, 17);
    }

    #[test]
    fn new_audios_keep_their_duration_and_waveform() {
        let store = ChatStore::in_memory().unwrap();
        let m = Message {
            kind: MessageKind::Audio,
            raw: voice_note(9),
            ..message("V", 1, false, "")
        };
        store.apply(&[Change::New(m)], true, None).unwrap();
        let stored = &store.messages(CHAT, None, 10).unwrap()[0];
        assert_eq!(
            (stored.seconds, stored.waveform.as_slice(), stored.voice),
            (9, [0, 2, 100, 50].as_slice(), true)
        );
        let chat = &store.chats().unwrap()[0];
        assert_eq!(
            (chat.preview_kind, chat.preview_seconds),
            (MessageKind::Audio, 9)
        );
    }

    #[test]
    fn buttons_are_kept_with_the_message() {
        let store = ChatStore::in_memory().unwrap();
        let button = MessageButton {
            text: "Start".into(),
            url: "https://wa.me/x".into(),
            ..MessageButton::default()
        };
        let m = Message {
            buttons: vec![button.clone()],
            ..message("B", 1, false, "Pay faster")
        };
        store.apply(&[Change::New(m)], true, None).unwrap();
        assert_eq!(store.messages(CHAT, None, 10).unwrap()[0].buttons, [button]);
    }

    const GROUP: &str = "1203@g.us";

    fn poll(id: &str, options: &[&str], single: bool) -> Message {
        let options: Vec<Value> = options
            .iter()
            .map(|name| json!({"optionName": name}))
            .collect();
        Message {
            chat: GROUP.into(),
            kind: MessageKind::Poll,
            raw: json!({"pollCreationMessageV3": {"name": "Lunch?", "options": options,
                "selectableOptionsCount": u8::from(single)}}),
            ..message(id, 1, false, "Lunch?")
        }
    }

    fn vote(voter: &str, options: &[&str], ts: i64) -> PollVote {
        PollVote {
            voter: voter.into(),
            options: options.iter().map(|name| option_hash(name)).collect(),
            ts,
        }
    }

    /// An option of a poll as `(name, votes, mine, voters)`.
    type Counted = (String, u32, bool, Vec<String>);

    /// The options of the poll `id` and how many people voted.
    fn tally(store: &ChatStore, id: &str) -> (Vec<Counted>, u32) {
        match store.message(GROUP, id).unwrap().unwrap().details {
            Some(Details::Poll {
                options, voters, ..
            }) => (
                options
                    .into_iter()
                    .map(|o| (o.name, o.votes, o.mine, o.voters))
                    .collect(),
                voters,
            ),
            other => panic!("{other:?}"),
        }
    }

    fn counted(name: &str, votes: u32, mine: bool, voters: &[&str]) -> Counted {
        (
            name.into(),
            votes,
            mine,
            voters.iter().map(|v| (*v).to_owned()).collect(),
        )
    }

    #[test]
    fn poll_votes_are_counted_into_the_options() {
        let store = ChatStore::in_memory().unwrap();
        store.set_meta(BIND_OWNER, "5599").unwrap();
        store
            .set_contacts(&[("5521@s.whatsapp.net".into(), "Bia".into())])
            .unwrap();
        store
            .apply(&[Change::New(poll("P", &["Yes", "No"], false))], true, None)
            .unwrap();
        assert_eq!(
            tally(&store, "P"),
            (
                vec![counted("Yes", 0, false, &[]), counted("No", 0, false, &[])],
                0
            )
        );

        let votes = [
            vote("5521@s.whatsapp.net", &["Yes", "No"], 10),
            vote("5531@s.whatsapp.net", &["No"], 11),
            // Ours, from the phone; and a vote for an option the poll lacks.
            vote("5599@s.whatsapp.net", &["Yes"], 12),
            vote("5541@s.whatsapp.net", &["Maybe"], 13),
        ];
        assert!(store.set_poll_votes(GROUP, "P", &votes).unwrap());
        // The same votes again change nothing.
        assert!(!store.set_poll_votes(GROUP, "P", &votes).unwrap());
        assert_eq!(
            tally(&store, "P"),
            (
                vec![
                    counted("Yes", 2, true, &["Bia"]),
                    counted("No", 2, false, &["Bia", "+5531"])
                ],
                3
            )
        );
        // The page read carries the same counts.
        let listed = &store.messages(GROUP, None, 10).unwrap()[0];
        assert!(matches!(
            &listed.details,
            Some(Details::Poll {
                voters: 3,
                multiple: true,
                ..
            })
        ));

        // A newer vote replaces the voter's, an older one does not, and a
        // voter the server no longer lists keeps the vote held.
        let later = [
            vote("5521@s.whatsapp.net", &[], 20),
            vote("5531@s.whatsapp.net", &["Yes"], 5),
        ];
        assert!(store.set_poll_votes(GROUP, "P", &later).unwrap());
        assert_eq!(
            tally(&store, "P"),
            (
                vec![
                    counted("Yes", 1, true, &[]),
                    counted("No", 1, false, &["+5531"])
                ],
                2
            )
        );

        // Our own vote, and its withdrawal.
        store
            .set_own_vote(GROUP, "P", &["No".to_owned()], 30)
            .unwrap();
        assert_eq!(
            tally(&store, "P").0,
            [
                counted("Yes", 0, false, &[]),
                counted("No", 2, true, &["+5531"])
            ]
        );
        store.set_own_vote(GROUP, "P", &[], 31).unwrap();
        assert_eq!(tally(&store, "P").1, 1);

        // Deleting the poll forgets its votes.
        store
            .apply(
                &[Change::Revoke {
                    chat: GROUP.into(),
                    target: "P".into(),
                }],
                true,
                None,
            )
            .unwrap();
        assert!(
            store
                .message(GROUP, "P")
                .unwrap()
                .unwrap()
                .details
                .is_none()
        );
        let held: i64 = store
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM poll_votes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(held, 0);
    }

    #[test]
    fn votes_under_a_lid_count_for_the_phone_number() {
        let store = ChatStore::in_memory().unwrap();
        store
            .apply(&[Change::New(poll("P", &["Yes", "No"], true))], true, None)
            .unwrap();
        store
            .set_poll_votes(GROUP, "P", &[vote("77@lid", &["Yes"], 10)])
            .unwrap();
        // The phone number is learned later; its own vote is the newer one.
        store
            .apply(
                &[Change::Alias {
                    lid: "77@lid".into(),
                    pn: "5521@s.whatsapp.net".into(),
                }],
                true,
                None,
            )
            .unwrap();
        store
            .set_poll_votes(GROUP, "P", &[vote("77:3@lid", &["No"], 11)])
            .unwrap();
        assert_eq!(
            tally(&store, "P"),
            (
                vec![
                    counted("Yes", 0, false, &[]),
                    counted("No", 1, false, &["+5521"])
                ],
                1
            )
        );
    }

    #[test]
    fn live_votes_ask_for_the_polls_results() {
        let store = ChatStore::in_memory().unwrap();
        let voted = Change::PollUpdate {
            chat: GROUP.into(),
            poll: "P".into(),
        };
        let applied = store
            .apply(&[voted.clone(), voted.clone()], true, None)
            .unwrap();
        assert_eq!(applied.polls, [(GROUP.to_owned(), "P".to_owned())]);
        // A vote is no message: no chat, no unread, nothing to notify.
        assert!(applied.chats.is_empty() && applied.incoming.is_empty());
        assert!(store.chats().unwrap().is_empty());
        // History carries no decrypted votes to read.
        assert!(store.apply(&[voted], false, None).unwrap().polls.is_empty());
    }

    #[test]
    fn cards_are_read_from_the_stored_proto() {
        let store = ChatStore::in_memory().unwrap();
        let contact = Message {
            kind: MessageKind::Contact,
            raw: json!({"contactMessage": {"displayName": "Bia",
                "vcard": "BEGIN:VCARD\nFN:Bia\nTEL;waid=5521977776666:+55 21 97777-6666\nEND:VCARD"}}),
            ..message("C", 1, false, "Bia")
        };
        store
            .apply(
                &[
                    Change::New(contact),
                    Change::New(message("T", 2, false, "hi")),
                ],
                true,
                None,
            )
            .unwrap();
        let list = store.messages(CHAT, None, 10).unwrap();
        assert!(matches!(
            &list[0].details,
            Some(Details::Contacts { contacts })
                if contacts[0].phones[0].jid == "5521977776666@s.whatsapp.net"
        ));
        assert!(list[1].details.is_none());
    }

    #[test]
    fn the_address_book_lists_named_phone_contacts() {
        let store = ChatStore::in_memory().unwrap();
        store
            .set_contacts(&[
                ("5521@s.whatsapp.net".into(), "bia".into()),
                ("5511@s.whatsapp.net".into(), "Ana".into()),
                ("77@lid".into(), "Lid".into()),
                ("5531@s.whatsapp.net".into(), String::new()),
            ])
            .unwrap();
        // A push name alone is not an address book entry.
        store.set_push_name("5541@s.whatsapp.net", "Caio").unwrap();
        let names: Vec<_> = store
            .contacts()
            .unwrap()
            .into_iter()
            .map(|c| (c.name, c.jid))
            .collect();
        assert_eq!(
            names,
            [
                ("Ana".to_owned(), "5511@s.whatsapp.net".to_owned()),
                ("bia".to_owned(), "5521@s.whatsapp.net".to_owned())
            ]
        );
    }

    #[test]
    fn version_9_stores_drop_votes_and_learn_cards_and_button_ids() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chats.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(SCHEMA).unwrap();
            let label = |text: &str| json!([{"text": text, "url": ""}]).to_string();
            for (id, ts, kind, body, buttons, raw) in [
                (
                    "POLL",
                    1,
                    "poll",
                    "Lunch?",
                    label("Yes"),
                    json!({"pollCreationMessageV3": {"name": "Lunch?",
                        "options": [{"optionName": "Yes"}]}}),
                ),
                (
                    "VOTE",
                    2,
                    "unsupported",
                    "",
                    "[]".to_owned(),
                    json!({"pollUpdateMessage": {"pollCreationMessageKey": {"ID": "POLL"}}}),
                ),
                (
                    "EVENT",
                    3,
                    "unsupported",
                    "",
                    "[]".to_owned(),
                    json!({"eventMessage": {"name": "Churrasco", "startTime": 1767323045}}),
                ),
                (
                    "LIST",
                    4,
                    "text",
                    "Pick a day (edited)",
                    label("Mon"),
                    json!({"listMessage": {"description": "Pick a day",
                        "sections": [{"rows": [{"title": "Mon", "rowID": "1"}]}]}}),
                ),
                ("GONE", 5, "text", "", label("Old"), Value::Null),
                (
                    "RSVP",
                    6,
                    "unsupported",
                    "",
                    "[]".to_owned(),
                    json!({"encEventResponseMessage": {"encPayload": "eA=="}}),
                ),
            ] {
                conn.execute(
                    "INSERT INTO messages (chat, id, sender, ts, kind, body, buttons, raw)
                     VALUES (?1, ?2, ?1, ?3, ?4, ?5, ?6, ?7)",
                    params![CHAT, id, ts, kind, body, buttons, raw.to_string()],
                )
                .unwrap();
            }
            conn.execute(
                "INSERT INTO chats (jid, ts, preview_kind) VALUES (?1, 6, 'unsupported')",
                [CHAT],
            )
            .unwrap();
            conn.pragma_update(None, "user_version", 9).unwrap();
        }
        let store = ChatStore::open(&path).unwrap();
        let list = store.messages(CHAT, None, 10).unwrap();
        let ids: Vec<_> = list.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["POLL", "EVENT", "LIST", "GONE"]);
        // Poll options are the card's, not buttons.
        assert!(list[0].buttons.is_empty());
        assert!(
            matches!(&list[0].details, Some(Details::Poll { options, .. }) if options.len() == 1)
        );
        assert_eq!(
            (list[1].kind, list[1].body.as_str()),
            (MessageKind::Event, "Churrasco")
        );
        assert!(matches!(
            list[1].details,
            Some(Details::Event {
                starts: 1767323045,
                ..
            })
        ));
        // The row can be answered now; its edited text is kept.
        assert_eq!(list[2].body, "Pick a day (edited)");
        assert_eq!(
            list[2].buttons[0].reply.as_ref().map(|r| r.id.as_str()),
            Some("1")
        );
        assert!(list[3].buttons.is_empty());
        // The chat's preview is its newest message left.
        let chat = &store.chats().unwrap()[0];
        assert_eq!(chat.preview_kind, MessageKind::Text);
        drop(store);
        let version: i64 = Connection::open(&path)
            .unwrap()
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 11);
    }

    /// `SCHEMA` before the context columns (`user_version` 10).
    fn schema_without_context_info() -> String {
        let columns = [
            "    -- Forwarding score: 0 when the message was not forwarded.\n    forwarded INTEGER NOT NULL DEFAULT 0,\n",
            "    -- JSON list of the JIDs the text mentions.\n    mentions TEXT NOT NULL DEFAULT '[]',\n",
        ];
        columns.iter().fold(SCHEMA.to_owned(), |schema, column| {
            assert!(schema.contains(column));
            schema.replace(column, "")
        })
    }

    #[test]
    fn version_10_stores_learn_forwards_mentions_and_button_details() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chats.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(&schema_without_context_info()).unwrap();
            let label = |text: &str| json!([{"text": text, "url": "", "reply": null}]).to_string();
            for (id, ts, buttons, raw) in [
                (
                    "FWD",
                    1,
                    "[]".to_owned(),
                    json!({"extendedTextMessage": {"text": "oi @5521", "contextInfo": {
                        "isForwarded": true, "forwardingScore": 7,
                        "mentionedJID": ["5521:3@s.whatsapp.net"]}}}),
                ),
                (
                    "TXT",
                    2,
                    "[]".to_owned(),
                    json!({"conversation": "isForwarded"}),
                ),
                (
                    "CODE",
                    3,
                    label("Copy code: SAVE10"),
                    json!({"interactiveMessage": {"body": {"text": "Coupon"},
                    "InteractiveMessage": {"NativeFlowMessage": {"buttons": [{
                        "name": "cta_copy", "buttonParamsJSON":
                        json!({"display_text": "Copy code", "copy_code": "SAVE10"}).to_string()
                    }]}}}}),
                ),
            ] {
                conn.execute(
                    "INSERT INTO messages (chat, id, sender, ts, kind, body, buttons, raw)
                     VALUES (?1, ?2, ?1, ?3, 'text', '', ?4, ?5)",
                    params![CHAT, id, ts, buttons, raw.to_string()],
                )
                .unwrap();
            }
            conn.execute("INSERT INTO chats (jid, ts) VALUES (?1, 3)", [CHAT])
                .unwrap();
            conn.pragma_update(None, "user_version", 10).unwrap();
        }
        let store = ChatStore::open(&path).unwrap();
        store
            .set_contacts(&[("5521@s.whatsapp.net".into(), "Bia".into())])
            .unwrap();
        let list = store.messages(CHAT, None, 10).unwrap();
        assert_eq!(list[0].forwarded, 7);
        assert_eq!(
            list[0].mentions,
            [Mention {
                jid: "5521@s.whatsapp.net".into(),
                name: "Bia".into()
            }]
        );
        assert_eq!((list[1].forwarded, list[1].mentions.len()), (0, 0));
        assert_eq!(
            (
                list[2].buttons[0].text.as_str(),
                list[2].buttons[0].copy.as_str()
            ),
            ("Copy code", "SAVE10")
        );
    }

    #[test]
    fn new_messages_keep_their_forwarding_and_mentions() {
        let store = ChatStore::in_memory().unwrap();
        let forwarded = Message {
            raw: json!({"imageMessage": {"caption": "veja", "contextInfo": {
                "isForwarded": true, "mentionedJID": ["77@lid", "not a jid"]}}}),
            ..message("F", 1, false, "veja")
        };
        store
            .apply(
                &[
                    Change::Alias {
                        lid: "77@lid".into(),
                        pn: "5521@s.whatsapp.net".into(),
                    },
                    Change::New(forwarded),
                ],
                true,
                None,
            )
            .unwrap();
        let stored = &store.messages(CHAT, None, 10).unwrap()[0];
        // Forwarded once has no score; a mention keeps the JID the text
        // names and is shown by the contact's number.
        assert_eq!(stored.forwarded, 1);
        assert_eq!(
            stored.mentions,
            [Mention {
                jid: "77@lid".into(),
                name: "+5521".into()
            }]
        );
    }

    #[test]
    fn the_echo_of_a_sent_file_brings_the_proto_to_download_it_again() {
        let store = ChatStore::in_memory().unwrap();
        let pending = Message {
            kind: MessageKind::Image,
            file_name: "a.jpg".into(),
            ..message("L1", 1, true, "caption")
        };
        store.apply(&[Change::New(pending)], true, None).unwrap();
        assert!(media_message(&store.media(CHAT, "L1").unwrap().unwrap().0).is_none());
        let proto = json!({"imageMessage": {"caption": "caption", "directPath": "/v/x",
            "mediaKey": "a2V5", "mimetype": "image/jpeg"}});
        let echo = Message {
            kind: MessageKind::Image,
            status: Status::Sent,
            raw: proto.clone(),
            ..message("L1", 1, true, "caption")
        };
        store
            .apply(&[Change::New(echo.clone())], true, None)
            .unwrap();
        assert_eq!(store.media(CHAT, "L1").unwrap().unwrap().0, proto);
        // A later copy does not replace a proto already held.
        let other = Message {
            raw: json!({"imageMessage": {"directPath": "/v/other"}}),
            ..echo
        };
        store.apply(&[Change::New(other)], true, None).unwrap();
        assert_eq!(store.media(CHAT, "L1").unwrap().unwrap().0, proto);
        // A text echo leaves our copy as it is.
        store
            .apply(&[Change::New(message("T1", 2, true, "hi"))], true, None)
            .unwrap();
        let text = Message {
            raw: json!({"extendedTextMessage": {"text": "hi"}}),
            ..message("T1", 2, true, "hi")
        };
        store.apply(&[Change::New(text)], true, None).unwrap();
        assert_eq!(
            store.media(CHAT, "T1").unwrap().unwrap().0,
            json!({"conversation": "hi"})
        );
    }

    #[test]
    fn an_edit_of_a_deleted_message_is_ignored() {
        let store = ChatStore::in_memory().unwrap();
        let target = || (CHAT.to_owned(), "M".to_owned());
        let (chat, id) = target();
        store
            .apply(
                &[
                    Change::New(message("M", 1, false, "secret")),
                    Change::Revoke { chat, target: id },
                ],
                true,
                None,
            )
            .unwrap();
        let (chat, id) = target();
        store
            .apply(
                &[Change::Edit {
                    chat,
                    target: id,
                    body: "edited".into(),
                }],
                true,
                None,
            )
            .unwrap();
        let stored = &store.messages(CHAT, None, 10).unwrap()[0];
        assert_eq!(
            (stored.revoked, stored.edited, stored.body.as_str()),
            (true, false, "")
        );
    }
}
