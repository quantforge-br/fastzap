//! Commands of the native Evolution Go chat. The admin key is accepted only by
//! the setup commands and goes straight to the keyring; nothing returned here
//! carries the admin key or an instance token.

use std::path::PathBuf;
use std::sync::Arc;

use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, State};
use ts_rs::TS;

use super::CommandResult;
use crate::accounts::{Account, AccountKind, AccountPatch, EvolutionConfig, NewAccount};
use crate::app::{effects, state::AppState};
use crate::evolution::client::{
    self, AdminKey, ButtonAnswer, Client, Contact, InstanceSummary, InstanceToken, MediaKind,
    MediaUpload, QrCode, Quote,
};
use crate::evolution::model::{
    self, Change, Details, Message, MessageKind, QuoteRef, Status, bare_jid,
};
use crate::evolution::store::{self, ChatMessage, ChatSummary, MessageAnchor};
use crate::evolution::{self as evo, Connection, Evolution, Session};
use crate::i18n::tr;
use crate::secrets::{self, Secret};
use crate::upload::{MAX_UPLOAD, UploadError, mime_for, read_upload};

const MAX_TEXT: usize = 65_536;
const PAGE_MAX: u32 = 200;
/// WhatsApp's limits for a poll.
const MAX_POLL_OPTIONS: usize = 12;
const MAX_POLL_QUESTION: usize = 255;
const MAX_POLL_OPTION: usize = 100;
const MAX_CONTACT_NAME: usize = 100;
/// The server's limit for the text quoted with a button reply, in bytes.
const MAX_QUOTED_TEXT: usize = 4000;

fn session(app: &AppHandle, account_id: i64) -> CommandResult<Arc<Session>> {
    app.state::<Evolution>()
        .session(account_id)
        .ok_or_else(|| tr("This account is not connected to Evolution Go.").into())
}

fn admin_client(base_url: &str, admin_key: &str) -> CommandResult<(Client, AdminKey)> {
    let base = client::parse_base_url(base_url)?;
    let key = admin_key.trim();
    if key.is_empty() {
        return Err(tr("Enter the server's admin key.").into());
    }
    Ok((Client::new(base)?, AdminKey(Secret::new(key))))
}

/// Instances on a server, without their tokens.
#[tauri::command]
pub async fn evo_instances(
    base_url: String,
    admin_key: String,
) -> CommandResult<Vec<InstanceSummary>> {
    let (client, admin) = admin_client(&base_url, &admin_key)?;
    Ok(client
        .instances(&admin)
        .await?
        .iter()
        .map(|row| row.summary())
        .collect())
}

#[derive(Debug, Deserialize, TS)]
#[serde(tag = "mode", rename_all = "snake_case")]
#[ts(export)]
pub enum InstanceChoice {
    Existing { id: String },
    Create { name: String },
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct EvolutionSetup {
    /// Reconfigure this account instead of creating one.
    #[ts(type = "number | null")]
    pub account_id: Option<i64>,
    pub name: String,
    pub icon: Option<String>,
    pub base_url: String,
    /// Empty keeps the stored key (reconfiguring only).
    pub admin_key: String,
    pub instance: InstanceChoice,
}

/// Create or reconfigure an Evolution Go account. Creating an instance is a
/// server-side change made only from this explicit request.
#[tauri::command]
pub async fn evo_setup(
    app: AppHandle,
    state: State<'_, AppState>,
    setup: EvolutionSetup,
) -> CommandResult<Account> {
    let current = match setup.account_id {
        Some(id) => {
            let account = state.accounts.get(id)?;
            if account.kind != AccountKind::EvolutionGo {
                return Err(tr("not an Evolution Go account").into());
            }
            Some(account)
        }
        None => None,
    };
    let admin_key = match (setup.admin_key.trim(), &current) {
        ("", Some(account)) => {
            if !saved_key_applies(account.evolution.as_ref(), &setup.base_url) {
                return Err(tr("Enter the server's admin key.").into());
            }
            state
                .secrets
                .get(&secrets::evolution_admin_key(account.id))?
                .map(|s| s.expose().to_owned())
                .unwrap_or_default()
        }
        (key, _) => key.to_owned(),
    };
    let (client, admin) = admin_client(&setup.base_url, &admin_key)?;
    let base_url = client.base().to_string().trim_end_matches('/').to_owned();
    let (instance_id, instance_name, token) = match &setup.instance {
        InstanceChoice::Existing { id } => {
            let row = client.instance(&admin, id).await?;
            let token = row
                .token()
                .ok_or_else(|| tr("The instance has no token."))?;
            (row.id.clone(), row.name.clone(), token)
        }
        InstanceChoice::Create { name } => {
            let name = name.trim();
            if name.is_empty() {
                return Err(tr("Enter a name for the new instance.").into());
            }
            let token = InstanceToken::generate();
            let id = client.create_instance(&admin, name, &token).await?;
            (id, name.to_owned(), token)
        }
    };
    let evolution = EvolutionConfig {
        base_url,
        instance_id: Some(instance_id),
        instance_name: Some(instance_name),
    };
    let account = match current {
        Some(current) => {
            let id = current.id;
            // Credentials first, so a keyring failure leaves the account on
            // its old instance with its old credentials.
            let previous = credentials(&state, id)?;
            if let Err(e) = store_credentials(&state, id, &admin, &token) {
                restore_credentials(&state, id, previous);
                return Err(e);
            }
            let patch = AccountPatch {
                name: Some(setup.name.trim().to_owned()).filter(|n| !n.is_empty()),
                evolution: Some(evolution),
                ..Default::default()
            };
            match state.accounts.update(id, patch) {
                Ok(account) => account,
                Err(e) => {
                    restore_credentials(&state, id, previous);
                    return Err(e.into());
                }
            }
        }
        None => {
            let system = state.settings.get().system;
            let account = state.accounts.create_within(
                NewAccount {
                    name: setup.name.trim().to_owned(),
                    icon: setup.icon,
                    kind: AccountKind::EvolutionGo,
                    evolution: Some(evolution),
                },
                system.max_accounts,
                system.whatsapp_web_enabled,
            )?;
            if let Err(e) = store_credentials(&state, account.id, &admin, &token) {
                restore_credentials(&state, account.id, (None, None));
                let _ = state.accounts.delete(account.id);
                return Err(e);
            }
            account
        }
    };
    // New credentials or instance: restart the session once the old one
    // closed its socket, or the server would drop the new one with it.
    evo::stop(&app, account.id).await;
    effects::accounts_changed(&app)?;
    Ok(account)
}

/// Whether the account's saved admin key may go to `requested`: only to the
/// server it was saved for.
fn saved_key_applies(saved: Option<&EvolutionConfig>, requested: &str) -> bool {
    let saved = saved.and_then(|c| client::parse_base_url(&c.base_url).ok());
    saved.is_some() && saved == client::parse_base_url(requested).ok()
}

type Credentials = (Option<Secret>, Option<Secret>);

/// The account's saved admin key and instance token.
fn credentials(state: &AppState, account_id: i64) -> CommandResult<Credentials> {
    Ok((
        state
            .secrets
            .get(&secrets::evolution_admin_key(account_id))?,
        state
            .secrets
            .get(&secrets::evolution_instance_token(account_id))?,
    ))
}

fn store_credentials(
    state: &AppState,
    account_id: i64,
    admin: &AdminKey,
    token: &InstanceToken,
) -> CommandResult<()> {
    state
        .secrets
        .set(&secrets::evolution_admin_key(account_id), &admin.0)
        .and_then(|()| {
            state
                .secrets
                .set(&secrets::evolution_instance_token(account_id), &token.0)
        })
        .map_err(|e| {
            format!(
                "{}: {e}",
                tr("Could not save the credentials in the keyring")
            )
            .into()
        })
}

/// Put back what `credentials` read; best effort, after a failed setup.
fn restore_credentials(state: &AppState, account_id: i64, (admin, token): Credentials) {
    for (key, value) in [
        (secrets::evolution_admin_key(account_id), admin),
        (secrets::evolution_instance_token(account_id), token),
    ] {
        let restored = match value {
            Some(value) => state.secrets.set(&key, &value),
            None => state.secrets.delete(&key),
        };
        if let Err(e) = restored {
            log::warn!("evolution credentials could not be restored: {e}");
        }
    }
}

#[tauri::command]
pub fn evo_connection(app: AppHandle, account_id: i64) -> Connection {
    app.state::<Evolution>().connection(account_id)
}

/// Retry now (e.g. after the server came back). A linked phone whose client
/// has no socket is started again on the server.
#[tauri::command]
pub async fn evo_reconnect(app: AppHandle, account_id: i64) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    let status = evo::ensure_connected(&app, &session).await;
    if status.is_some_and(|s| !s.connected) {
        evo::restart_client(&app, &session).await?;
    }
    Ok(())
}

/// The server restarts a logged-in client to make a new QR, so this only
/// runs while WhatsApp is not linked.
async fn unlinked(session: &Session) -> CommandResult<()> {
    if session.client.status(&session.token).await?.logged_in {
        return Err(tr("WhatsApp is already linked to this instance.").into());
    }
    Ok(())
}

#[tauri::command]
pub async fn evo_qr(app: AppHandle, account_id: i64) -> CommandResult<QrCode> {
    let session = session(&app, account_id)?;
    unlinked(&session).await?;
    Ok(session.client.qr(&session.token).await?)
}

/// Open the passkey ceremony page (web.whatsapp.com with the server's
/// helper extension) in the system browser.
#[tauri::command]
pub async fn evo_open_passkey(app: AppHandle, account_id: i64) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    unlinked(&session).await?;
    let url = session.client.qr(&session.token).await?.passkey_open_url;
    if !url.starts_with("https://web.whatsapp.com/#wapk=") {
        return Err(tr("No passkey request is pending.").into());
    }
    tauri_plugin_opener::open_url(url, None::<&str>)?;
    Ok(())
}

#[tauri::command]
pub async fn evo_pair_phone(
    app: AppHandle,
    account_id: i64,
    phone: String,
) -> CommandResult<String> {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    if !(7..=15).contains(&digits.len()) {
        return Err(tr("Enter the phone number with country code.").into());
    }
    let session = session(&app, account_id)?;
    unlinked(&session).await?;
    Ok(session.client.pair_phone(&session.token, &digits).await?)
}

/// Unlink WhatsApp from the instance (the instance itself is kept).
#[tauri::command]
pub async fn evo_logout(app: AppHandle, account_id: i64) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    // The LoggedOut event updates the state; pairing again is a separate
    // request (`evo_reconnect`).
    session.client.logout(&session.token).await?;
    Ok(())
}

#[tauri::command]
pub fn evo_chats(app: AppHandle, account_id: i64) -> CommandResult<Vec<ChatSummary>> {
    Ok(session(&app, account_id)?.store.chats()?)
}

#[tauri::command]
pub fn evo_messages(
    app: AppHandle,
    account_id: i64,
    chat: String,
    before: Option<MessageAnchor>,
    limit: u32,
) -> CommandResult<Vec<ChatMessage>> {
    Ok(session(&app, account_id)?
        .store
        .messages(&chat, before, limit.clamp(1, PAGE_MAX))?)
}

/// The chat shown in the UI (no notifications for it while focused).
#[tauri::command]
pub fn evo_set_open_chat(
    app: AppHandle,
    account_id: i64,
    chat: Option<String>,
) -> CommandResult<()> {
    session(&app, account_id)?.set_open_chat(chat);
    Ok(())
}

/// Clear the chat's unread count and send read receipts.
#[tauri::command]
pub async fn evo_mark_read(app: AppHandle, account_id: i64, chat: String) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let ids = session.store.mark_read(&chat)?;
    evo::refresh_unread(&app, &session);
    let _ = app.emit(evo::EVOLUTION_EVENT, evo::UiEvent::Chats { account_id });
    // Its notifications are tagged with the chat.
    crate::notifications::close_tag(&app, account_id, &chat).await;
    if !ids.is_empty() {
        session
            .client
            .mark_read(&session.token, &chat, &ids)
            .await?;
    }
    Ok(())
}

#[tauri::command]
pub async fn evo_typing(
    app: AppHandle,
    account_id: i64,
    chat: String,
    composing: bool,
) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let state = if composing { "composing" } else { "paused" };
    session
        .client
        .presence(&session.token, &chat, state)
        .await?;
    Ok(())
}

/// The reply target of a send, with the kind and text shown above our copy.
fn quote_for(session: &Session, chat: &str, id: Option<&str>) -> CommandResult<Option<QuoteRef>> {
    let Some(id) = id.filter(|id| !id.is_empty()) else {
        return Ok(None);
    };
    let Some(quoted) = session.store.message(chat, id)? else {
        return Ok(None);
    };
    let participant = if quoted.from_me {
        bare_jid(&session.own_jid())
    } else if quoted.sender.is_empty() {
        chat.to_owned()
    } else {
        quoted.sender
    };
    let text = if quoted.body.is_empty() && quoted.kind == MessageKind::Document {
        quoted.file_name
    } else {
        quoted.body
    };
    Ok(Some(QuoteRef {
        id: quoted.id,
        participant,
        kind: quoted.kind,
        text,
    }))
}

fn client_quote(quote: &QuoteRef) -> Quote {
    Quote {
        message_id: quote.id.clone(),
        participant: quote.participant.clone(),
    }
}

fn pending_message(
    chat: &str,
    kind: MessageKind,
    body: &str,
    file_name: &str,
    mime: &str,
) -> Message {
    Message {
        id: store::new_message_id(),
        chat: chat.to_owned(),
        sender: String::new(),
        from_me: true,
        ts: chrono::Utc::now().timestamp(),
        kind,
        body: body.to_owned(),
        file_name: file_name.to_owned(),
        mime: mime.to_owned(),
        buttons: Vec::new(),
        push_name: String::new(),
        quote: None,
        status: Status::Pending,
        raw: serde_json::json!({"conversation": body}),
    }
}

/// Our copy of a card being sent: `raw` is its proto, as the server will
/// echo it, so it shows like a received one.
fn pending_card(chat: &str, kind: MessageKind, body: &str, raw: serde_json::Value) -> Message {
    Message {
        raw,
        ..pending_message(chat, kind, body, "", "")
    }
}

/// Record the outcome of a send. A timeout is `Unknown`: it may have gone
/// out, so it is never retried automatically.
fn finish_send(
    app: &AppHandle,
    session: &Session,
    chat: &str,
    local: &str,
    result: Result<String, client::EvoError>,
) -> CommandResult<()> {
    let outcome = match result {
        Ok(server) => {
            session.store.confirm_sent(chat, local, &server)?;
            Ok(())
        }
        Err(client::EvoError::Ambiguous) => {
            session.store.set_status(chat, local, Status::Unknown)?;
            Err(tr("The server did not confirm the message; it may have been sent.").into())
        }
        Err(e) => {
            session.store.set_status(chat, local, Status::Failed)?;
            Err(e.into())
        }
    };
    let _ = app.emit(
        evo::EVOLUTION_EVENT,
        evo::UiEvent::Messages {
            account_id: session.account_id,
            chat: chat.to_owned(),
        },
    );
    // The chat list shows the ticks of our newest message.
    let _ = app.emit(
        evo::EVOLUTION_EVENT,
        evo::UiEvent::Chats {
            account_id: session.account_id,
        },
    );
    outcome
}

fn insert_pending(
    app: &AppHandle,
    session: &Session,
    mut message: Message,
    quote: Option<QuoteRef>,
) -> CommandResult<()> {
    message.quote = quote;
    let applied = session.store.apply(&[Change::New(message)], true, None)?;
    evo::after_apply(app, session, applied);
    Ok(())
}

#[tauri::command]
pub async fn evo_send_text(
    app: AppHandle,
    account_id: i64,
    chat: String,
    text: String,
    quote: Option<String>,
) -> CommandResult<()> {
    let text = text.trim_end().to_owned();
    if text.trim().is_empty() || text.len() > MAX_TEXT {
        return Err(tr("The message is empty or too long.").into());
    }
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let quote = quote_for(&session, &chat, quote.as_deref())?;
    let sent_quote = quote.as_ref().map(client_quote);
    let message = pending_message(&chat, MessageKind::Text, &text, "", "");
    let local = message.id.clone();
    insert_pending(&app, &session, message, quote)?;
    let result = session
        .client
        .send_text(&session.token, &chat, &text, &local, sent_quote.as_ref())
        .await;
    finish_send(&app, &session, &chat, &local, result)
}

/// What sending an outbox message again takes.
enum Resend {
    Text,
    Media {
        mime: String,
        bytes: Vec<u8>,
    },
    Contact {
        name: String,
        phone: String,
    },
    Poll {
        options: Vec<String>,
        multiple: bool,
    },
}

/// The name and number of the contact an outbox message shares.
fn contact_to_resend(details: Option<&Details>) -> Option<(String, String)> {
    let Some(Details::Contacts { contacts }) = details else {
        return None;
    };
    let contact = contacts.first()?;
    let phone: String = contact
        .phones
        .first()?
        .number
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    (!contact.name.is_empty() && !phone.is_empty()).then(|| (contact.name.clone(), phone))
}

/// The options of the poll an outbox message creates, and whether several
/// may be chosen.
fn poll_to_resend(details: Option<&Details>) -> Option<(Vec<String>, bool)> {
    let Some(Details::Poll {
        options, multiple, ..
    }) = details
    else {
        return None;
    };
    Some((options.iter().map(|o| o.name.clone()).collect(), *multiple))
}

/// Send a failed or unconfirmed message of ours again with the same id, so
/// WhatsApp can drop a duplicate if the first attempt did arrive. A file is
/// sent from the copy kept as its media cache.
#[tauri::command]
pub async fn evo_retry(
    app: AppHandle,
    account_id: i64,
    chat: String,
    id: String,
) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let Some(message) = session.store.message(&chat, &id)? else {
        return Err(tr("message not found").into());
    };
    let refused = || tr("Only messages that were not sent can be sent again.");
    if !message.from_me || !matches!(message.status, Status::Failed | Status::Unknown) {
        return Err(refused().into());
    }
    let resend = match message.kind {
        MessageKind::Text => Resend::Text,
        MessageKind::Image | MessageKind::Video | MessageKind::Audio | MessageKind::Document => {
            let Some((mime, bytes)) = cached_media(&session, &chat, &id).await? else {
                return Err(tr("The file of this message is gone; attach it again.").into());
            };
            Resend::Media { mime, bytes }
        }
        MessageKind::Contact => contact_to_resend(message.details.as_ref())
            .map(|(name, phone)| Resend::Contact { name, phone })
            .ok_or_else(refused)?,
        MessageKind::Poll => poll_to_resend(message.details.as_ref())
            .map(|(options, multiple)| Resend::Poll { options, multiple })
            .ok_or_else(refused)?,
        _ => return Err(refused().into()),
    };
    let quote = message.quote.as_ref().map(|q| Quote {
        message_id: q.id.clone(),
        participant: q.participant.clone(),
    });
    // A receipt may have confirmed it meanwhile.
    if !session.store.set_status(&chat, &id, Status::Pending)? {
        return Err(refused().into());
    }
    let (client, token) = (&session.client, &session.token);
    let result = match resend {
        Resend::Text => {
            client
                .send_text(token, &chat, &message.body, &id, quote.as_ref())
                .await
        }
        Resend::Media { mime, bytes } => {
            let upload = MediaUpload {
                kind: media_kind(&mime).0,
                bytes,
                filename: Some(message.file_name)
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| "file".to_owned()),
                mime,
                caption: message.body,
            };
            client
                .send_media(token, &chat, upload, &id, quote.as_ref())
                .await
        }
        Resend::Contact { name, phone } => {
            client
                .send_contact(token, &chat, &name, &phone, &id, quote.as_ref())
                .await
        }
        Resend::Poll { options, multiple } => {
            client
                .send_poll(token, &chat, &message.body, &options, multiple, &id)
                .await
        }
    };
    finish_send(&app, &session, &chat, &id, result)
}

/// Remove a message whose send failed or was never confirmed, with its cached
/// media. A copy the server did send comes back with its echo.
#[tauri::command]
pub fn evo_discard(app: AppHandle, account_id: i64, chat: String, id: String) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let Some(media) = session.store.discard(&chat, &id)? else {
        return Err(tr("Only messages that were not sent can be removed.").into());
    };
    if !media.is_empty() {
        let _ = std::fs::remove_file(session.media_dir.join(&media));
        let _ = std::fs::remove_file(session.media_dir.join(format!("{media}.type")));
    }
    let account_id = session.account_id;
    let _ = app.emit(
        evo::EVOLUTION_EVENT,
        evo::UiEvent::Messages {
            account_id,
            chat: chat.clone(),
        },
    );
    let _ = app.emit(evo::EVOLUTION_EVENT, evo::UiEvent::Chats { account_id });
    Ok(())
}

fn media_kind(mime: &str) -> (MediaKind, MessageKind) {
    match mime.split('/').next() {
        Some("image") if mime != "image/svg+xml" && mime != "image/gif" => {
            (MediaKind::Image, MessageKind::Image)
        }
        Some("video") => (MediaKind::Video, MessageKind::Video),
        Some("audio") => (MediaKind::Audio, MessageKind::Audio),
        _ => (MediaKind::Document, MessageKind::Document),
    }
}

/// Send a file: the dropped `path` when given, otherwise one chosen in the
/// picker; `false` when the picker was cancelled.
#[tauri::command]
pub async fn evo_send_file(
    app: AppHandle,
    account_id: i64,
    chat: String,
    caption: String,
    quote: Option<String>,
    path: Option<PathBuf>,
) -> CommandResult<bool> {
    use tauri_plugin_dialog::DialogExt;
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let path = match path {
        Some(path) => path,
        None => {
            let Some(path) = app
                .dialog()
                .file()
                .set_title(tr("Attach file"))
                .blocking_pick_file()
                .and_then(|p| p.into_path().ok())
            else {
                return Ok(false);
            };
            path
        }
    };
    let (path, bytes) = tokio::task::spawn_blocking(move || {
        read_upload(&path, MAX_UPLOAD).map(|bytes| (path, bytes))
    })
    .await??;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_owned();
    send_upload(&app, &session, &chat, &caption, quote, file_name, bytes)
        .await
        .map(|()| true)
}

/// Send a file pasted into the conversation, such as a copied image. The page
/// holds it in memory only, so `data` is its content in base64; `name` is
/// shown with the message and its extension decides the media type.
#[tauri::command]
pub async fn evo_send_pasted(
    app: AppHandle,
    account_id: i64,
    chat: String,
    caption: String,
    quote: Option<String>,
    name: String,
    data: String,
) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let bytes = tokio::task::spawn_blocking(move || decode_pasted(&data, MAX_UPLOAD)).await??;
    let file_name = pasted_file_name(&name);
    send_upload(&app, &session, &chat, &caption, quote, file_name, bytes).await
}

/// The bytes of a pasted file of at most `limit` bytes.
fn decode_pasted(data: &str, limit: u64) -> CommandResult<Vec<u8>> {
    // Checked on the text first, so an oversized paste is never decoded.
    if data.len() as u64 > limit.div_ceil(3) * 4 {
        return Err(UploadError::TooLarge.into());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| tr("The pasted file could not be read."))?;
    if bytes.len() as u64 > limit {
        return Err(UploadError::TooLarge.into());
    }
    Ok(bytes)
}

/// The name of a pasted file as the page reported it, without any directory
/// or control character; `file` when nothing is left.
fn pasted_file_name(name: &str) -> String {
    let name: String = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(255)
        .collect();
    let name = name.trim();
    if name.is_empty() || name.chars().all(|c| c == '.') {
        "file".to_owned()
    } else {
        name.to_owned()
    }
}

/// Send `bytes` as the media its file name stands for, keeping our copy as
/// the media cache of the sent message.
async fn send_upload(
    app: &AppHandle,
    session: &Session,
    chat: &str,
    caption: &str,
    quote: Option<String>,
    file_name: String,
    bytes: Vec<u8>,
) -> CommandResult<()> {
    let mime = mime_for(std::path::Path::new(&file_name));
    let (media, kind) = media_kind(mime);
    let quote = quote_for(session, chat, quote.as_deref())?;
    let sent_quote = quote.as_ref().map(client_quote);
    let message = pending_message(chat, kind, caption.trim(), &file_name, mime);
    let local = message.id.clone();
    insert_pending(app, session, message, quote)?;
    // Our copy serves as the media cache of the sent message.
    if let Ok(cached) = cache_bytes(session, chat, &local, &bytes, mime) {
        let _ = session.store.set_media_file(chat, &local, &cached);
    }
    let upload = MediaUpload {
        kind: media,
        bytes,
        filename: file_name,
        mime: mime.to_owned(),
        caption: caption.trim().to_owned(),
    };
    let result = session
        .client
        .send_media(&session.token, chat, upload, &local, sent_quote.as_ref())
        .await;
    finish_send(app, session, chat, &local, result)
}

/// `text` on one line, without control characters.
fn one_line(text: &str) -> String {
    let line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The phone's address book, for sharing a contact.
#[tauri::command]
pub fn evo_contacts(app: AppHandle, account_id: i64) -> CommandResult<Vec<Contact>> {
    Ok(session(&app, account_id)?.store.contacts()?)
}

/// Share a contact: its name and phone number with country code.
#[tauri::command]
pub async fn evo_send_contact(
    app: AppHandle,
    account_id: i64,
    chat: String,
    name: String,
    phone: String,
    quote: Option<String>,
) -> CommandResult<()> {
    let name = one_line(&name);
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    if name.is_empty() || name.chars().count() > MAX_CONTACT_NAME {
        return Err(tr("Enter the contact's name.").into());
    }
    if !(7..=15).contains(&digits.len()) {
        return Err(tr("Enter the phone number with country code.").into());
    }
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let quote = quote_for(&session, &chat, quote.as_deref())?;
    let sent_quote = quote.as_ref().map(client_quote);
    let raw = serde_json::json!({"contactMessage": {
        "displayName": name,
        "vcard": model::vcard(&name, &digits),
    }});
    let message = pending_card(&chat, MessageKind::Contact, &name, raw);
    let local = message.id.clone();
    insert_pending(&app, &session, message, quote)?;
    let result = session
        .client
        .send_contact(
            &session.token,
            &chat,
            &name,
            &digits,
            &local,
            sent_quote.as_ref(),
        )
        .await;
    finish_send(&app, &session, &chat, &local, result)
}

/// The question and options of a poll as they are sent, or why they cannot
/// be.
fn poll_draft(question: &str, options: &[String]) -> CommandResult<(String, Vec<String>)> {
    let question = one_line(question);
    if question.is_empty() || question.chars().count() > MAX_POLL_QUESTION {
        return Err(tr("Enter the poll's question.").into());
    }
    let mut unique: Vec<String> = Vec::new();
    for option in options.iter().map(|o| one_line(o)) {
        if option.chars().count() > MAX_POLL_OPTION {
            return Err(tr("A poll option is too long.").into());
        }
        if !option.is_empty() && !unique.contains(&option) {
            unique.push(option);
        }
    }
    if !(2..=MAX_POLL_OPTIONS).contains(&unique.len()) {
        return Err(tr("A poll needs 2 to 12 different options.").into());
    }
    Ok((question, unique))
}

/// Create a poll; `multiple` lets a voter choose several options.
#[tauri::command]
pub async fn evo_send_poll(
    app: AppHandle,
    account_id: i64,
    chat: String,
    question: String,
    options: Vec<String>,
    multiple: bool,
) -> CommandResult<()> {
    let (question, options) = poll_draft(&question, &options)?;
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let raw = serde_json::json!({"pollCreationMessageV3": {
        "name": question,
        "options": options.iter().map(|o| serde_json::json!({"optionName": o})).collect::<Vec<_>>(),
        "selectableOptionsCount": u8::from(!multiple),
    }});
    let message = pending_card(&chat, MessageKind::Poll, &question, raw);
    let local = message.id.clone();
    insert_pending(&app, &session, message, None)?;
    let result = session
        .client
        .send_poll(&session.token, &chat, &question, &options, multiple, &local)
        .await;
    finish_send(&app, &session, &chat, &local, result)
}

/// A route only newer servers have answered 404.
fn unsupported(err: client::EvoError, message: String) -> super::CommandError {
    match err {
        client::EvoError::NotFound => message.into(),
        other => other.into(),
    }
}

/// The author of a message as the server needs it to find the message:
/// only in groups, for messages of others.
fn participant_of(chat: &str, message: &ChatMessage) -> String {
    if store::is_group(chat) && !message.from_me {
        message.sender.clone()
    } else {
        String::new()
    }
}

/// Vote in a poll: `options` are the names of every option chosen, none to
/// withdraw the vote.
#[tauri::command]
pub async fn evo_poll_vote(
    app: AppHandle,
    account_id: i64,
    chat: String,
    id: String,
    options: Vec<String>,
) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let poll = session
        .store
        .message(&chat, &id)?
        .filter(|m| !m.revoked && m.status >= Status::Sent);
    let Some((
        poll,
        Details::Poll {
            options: known,
            multiple,
            ..
        },
    )) = poll.and_then(|m| m.details.clone().map(|details| (m, details)))
    else {
        return Err(tr("This poll is not available.").into());
    };
    let mut chosen: Vec<String> = Vec::new();
    for option in options {
        if !known.iter().any(|o| o.name == option) {
            return Err(tr("This poll has no such option.").into());
        }
        if !chosen.contains(&option) {
            chosen.push(option);
        }
    }
    if !multiple && chosen.len() > 1 {
        return Err(tr("This poll takes a single answer.").into());
    }
    let voted_at = session
        .client
        .poll_vote(
            &session.token,
            &chat,
            &id,
            poll.from_me,
            &participant_of(&chat, &poll),
            &chosen,
        )
        .await
        .map_err(|e| unsupported(e, tr("This server cannot vote in polls.")))?;
    session.store.set_own_vote(&chat, &id, &chosen, voted_at)?;
    let _ = app.emit(
        evo::EVOLUTION_EVENT,
        evo::UiEvent::Messages { account_id, chat },
    );
    Ok(())
}

/// Read a poll's votes from the server again; the conversation asks when it
/// shows the poll.
#[tauri::command]
pub async fn evo_poll_refresh(
    app: AppHandle,
    account_id: i64,
    chat: String,
    id: String,
) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    evo::refresh_poll(&app, &session, &chat, &id).await?;
    Ok(())
}

/// `text` cut at a character boundary to at most `max` bytes.
fn truncated(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Answer a business message by choosing its quick reply button or list row
/// number `index`, as tapping it on the phone does.
#[tauri::command]
pub async fn evo_button_reply(
    app: AppHandle,
    account_id: i64,
    chat: String,
    id: String,
    index: u32,
) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let target = session
        .store
        .message(&chat, &id)?
        .filter(|m| !m.from_me && !m.revoked);
    let Some((target, button, reply)) = target.and_then(|m| {
        let button = m.buttons.get(index as usize)?.clone();
        let reply = button.reply.clone()?;
        Some((m, button, reply))
    }) else {
        return Err(tr("This button cannot be answered here.").into());
    };
    let quote = quote_for(&session, &chat, Some(&id))?;
    let message = pending_message(&chat, MessageKind::Text, &button.text, "", "");
    let local = message.id.clone();
    insert_pending(&app, &session, message, quote)?;
    let result = session
        .client
        .button_reply(
            &session.token,
            &chat,
            &ButtonAnswer {
                id: &id,
                participant: &participant_of(&chat, &target),
                kind: reply.kind.as_str(),
                button_id: &reply.id,
                text: &button.text,
                index: reply.index,
                quoted: truncated(&target.body, MAX_QUOTED_TEXT),
            },
        )
        .await;
    finish_send(&app, &session, &chat, &local, result)
}

#[tauri::command]
pub async fn evo_react(
    app: AppHandle,
    account_id: i64,
    chat: String,
    id: String,
    emoji: String,
) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let Some(target) = session.store.message(&chat, &id)? else {
        return Err(tr("message not found").into());
    };
    let participant = participant_of(&chat, &target);
    session
        .client
        .react(
            &session.token,
            &chat,
            &id,
            target.from_me,
            &participant,
            &emoji,
        )
        .await?;
    let applied = session.store.apply(
        &[Change::Reaction {
            chat: chat.clone(),
            target: id,
            sender: String::new(),
            emoji,
        }],
        false,
        None,
    )?;
    evo::after_apply(&app, &session, applied);
    Ok(())
}

fn own_message(session: &Session, chat: &str, id: &str) -> CommandResult<ChatMessage> {
    match session.store.message(chat, id)? {
        Some(m) if m.from_me && !m.revoked && m.status >= Status::Sent => Ok(m),
        _ => Err(tr("Only your own sent messages can be changed.").into()),
    }
}

#[tauri::command]
pub async fn evo_edit(
    app: AppHandle,
    account_id: i64,
    chat: String,
    id: String,
    text: String,
) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let message = own_message(&session, &chat, &id)?;
    if message.kind != MessageKind::Text || text.trim().is_empty() || text.len() > MAX_TEXT {
        return Err(tr("Only text messages can be edited.").into());
    }
    session
        .client
        .edit(&session.token, &chat, &id, &text)
        .await?;
    let applied = session.store.apply(
        &[Change::Edit {
            chat: chat.clone(),
            target: id,
            body: text,
        }],
        false,
        None,
    )?;
    evo::after_apply(&app, &session, applied);
    Ok(())
}

/// Delete for everyone (own messages only).
#[tauri::command]
pub async fn evo_delete(
    app: AppHandle,
    account_id: i64,
    chat: String,
    id: String,
) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    own_message(&session, &chat, &id)?;
    session.client.delete(&session.token, &chat, &id).await?;
    let applied = session.store.apply(
        &[Change::Revoke {
            chat: chat.clone(),
            target: id,
        }],
        false,
        None,
    )?;
    evo::after_apply(&app, &session, applied);
    Ok(())
}

fn cache_bytes(
    session: &Session,
    chat: &str,
    id: &str,
    bytes: &[u8],
    mime: &str,
) -> std::io::Result<String> {
    let digest = Sha256::digest(format!("{chat}\0{id}"));
    let name = format!("{}.bin", hex::encode(&digest[..16]));
    std::fs::create_dir_all(&session.media_dir)?;
    write_atomic(&session.media_dir.join(&name), bytes)?;
    write_atomic(
        &session.media_dir.join(format!("{name}.type")),
        mime.as_bytes(),
    )?;
    Ok(name)
}

/// Readers see the old file or the whole new one, never a partial write,
/// even when two saves of the same media race.
fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", rand::random::<u64>()));
    let written = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

fn decode_media_data(data_url: &str, fallback_mime: &str) -> CommandResult<(String, Vec<u8>)> {
    let trimmed = data_url.trim();
    let (mime, data) = match trimmed.strip_prefix("data:") {
        Some(value) => {
            let (header, data) = value
                .split_once(',')
                .ok_or_else(|| tr("This media is no longer available."))?;
            let mime = header
                .split(';')
                .next()
                .filter(|mime| !mime.is_empty())
                .unwrap_or(fallback_mime)
                .to_owned();
            (mime, data)
        }
        // Evolution Go returns a data URL, but older servers and compatible
        // deployments may return the base64 payload alone.
        None => (fallback_mime.to_owned(), trimmed),
    };
    let compact: String = data.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&compact)
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(&compact))?;
    Ok((mime, bytes))
}

/// MIME type of a media proto, without its parameters.
fn proto_mime(raw: &serde_json::Value) -> String {
    evo::model::media_mime(raw)
        .trim()
        .split(';')
        .next()
        .filter(|mime| !mime.is_empty())
        .unwrap_or("application/octet-stream")
        .to_owned()
}

/// The cached file of a message as `(mime, bytes)`: the media downloaded
/// before, or our copy of a file we sent.
async fn cached_media(
    session: &Session,
    chat: &str,
    id: &str,
) -> CommandResult<Option<(String, Vec<u8>)>> {
    let Some((raw, file)) = session.store.media(chat, id)? else {
        return Err(tr("message not found").into());
    };
    if file.is_empty() || file.contains(['/', '\\']) {
        return Ok(None);
    }
    let Ok(bytes) = tokio::fs::read(session.media_dir.join(&file)).await else {
        return Ok(None);
    };
    let mime = std::fs::read_to_string(session.media_dir.join(format!("{file}.type")))
        .unwrap_or_else(|_| proto_mime(&raw));
    Ok(Some((mime, bytes)))
}

/// The message's media as `(mime, bytes)`, downloading it once.
async fn media_bytes(session: &Session, chat: &str, id: &str) -> CommandResult<(String, Vec<u8>)> {
    if let Some(cached) = cached_media(session, chat, id).await? {
        return Ok(cached);
    }
    let Some((raw, _)) = session.store.media(chat, id)? else {
        return Err(tr("message not found").into());
    };
    let stored_mime = proto_mime(&raw);
    if raw.is_null() {
        return Err(tr("This media is no longer available.").into());
    }
    let Some(message) = evo::model::media_message(&raw) else {
        return Err(tr("This media can only be opened on your phone.").into());
    };
    let data_url = session
        .client
        .download_media(&session.token, &message)
        .await?;
    let (mime, bytes) = decode_media_data(&data_url, &stored_mime)?;
    if let Ok(name) = cache_bytes(session, chat, id, &bytes, &mime) {
        let _ = session.store.set_media_file(chat, id, &name);
    }
    Ok((mime, bytes))
}

/// Media as a data URL for display.
#[tauri::command]
pub async fn evo_media(
    app: AppHandle,
    account_id: i64,
    chat: String,
    id: String,
) -> CommandResult<String> {
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let (mime, bytes) = media_bytes(&session, &chat, &id).await?;
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Download a message's media with the download settings, like a WhatsApp
/// Web download; it lands in the download history.
#[tauri::command]
pub async fn evo_save_media(
    app: AppHandle,
    account_id: i64,
    chat: String,
    id: String,
) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let (mime, bytes) = media_bytes(&session, &chat, &id).await?;
    let suggested = session
        .store
        .message(&chat, &id)?
        .map(|m| m.file_name)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| id.clone());
    crate::downloads::save_native(&app, account_id, &suggested, &mime, bytes).await?;
    Ok(())
}

/// Ask the phone for older messages of a chat; they arrive as a history sync.
#[tauri::command]
pub async fn evo_load_older(app: AppHandle, account_id: i64, chat: String) -> CommandResult<bool> {
    let session = session(&app, account_id)?;
    // A LID chat merged meanwhile is stored under the phone JID.
    let chat = session.store.canonical(&chat)?;
    let Some(anchor) = session.store.oldest_anchor(&chat)? else {
        return Ok(false);
    };
    session
        .client
        .history_sync(&session.token, &anchor, 50)
        .await?;
    Ok(true)
}

#[tauri::command]
pub async fn evo_avatar(
    app: AppHandle,
    account_id: i64,
    jid: String,
) -> CommandResult<Option<String>> {
    Ok(session(&app, account_id)?.avatar(&jid).await)
}

#[tauri::command]
pub async fn evo_refresh_contacts(app: AppHandle, account_id: i64) -> CommandResult<()> {
    let session = session(&app, account_id)?;
    evo::load_contacts(&app, &session).await;
    Ok(())
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct EvolutionInfo {
    pub base_url: String,
    pub instance_id: String,
    pub instance_name: String,
    pub has_admin_key: bool,
}

/// Saved configuration for the settings dialog (no secrets).
#[tauri::command]
pub fn evo_info(
    state: State<'_, AppState>,
    account_id: i64,
) -> CommandResult<Option<EvolutionInfo>> {
    let account = state.accounts.get(account_id)?;
    Ok(account.evolution.map(|config| EvolutionInfo {
        base_url: config.base_url,
        instance_id: config.instance_id.unwrap_or_default(),
        instance_name: config.instance_name.unwrap_or_default(),
        has_admin_key: state
            .secrets
            .get(&secrets::evolution_admin_key(account_id))
            .ok()
            .flatten()
            .is_some(),
    }))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn files_map_to_whatsapp_media_types() {
        assert_eq!(media_kind(mime_for(Path::new("a.JPG"))).0, MediaKind::Image);
        assert_eq!(
            media_kind(mime_for(Path::new("a.gif"))).0,
            MediaKind::Document
        );
        assert_eq!(
            media_kind(mime_for(Path::new("a.opus"))).0,
            MediaKind::Audio
        );
        assert_eq!(
            media_kind(mime_for(Path::new("a.mp4"))).1,
            MessageKind::Video
        );
        assert_eq!(
            media_kind(mime_for(Path::new("a.xyz"))).0,
            MediaKind::Document
        );
    }

    #[test]
    fn pasted_files_decode_up_to_the_limit() {
        let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
        assert_eq!(decode_pasted(&encode(&[7; 16]), 16).unwrap(), vec![7; 16]);
        assert!(decode_pasted("", 16).unwrap().is_empty());
        // 17 bytes encode to the same length as 18, the most 16 allows.
        for size in [17, 19, 64] {
            let err = decode_pasted(&encode(&vec![7; size]), 16).unwrap_err();
            assert_eq!(err.message, tr("The file is larger than 100 MB."));
        }
        let err = decode_pasted("not base64!", 16).unwrap_err();
        assert_eq!(err.message, tr("The pasted file could not be read."));
    }

    #[test]
    fn pasted_names_keep_only_a_plain_file_name() {
        assert_eq!(pasted_file_name("image.png"), "image.png");
        assert_eq!(pasted_file_name("/home/me/Photo 1.JPG"), "Photo 1.JPG");
        assert_eq!(pasted_file_name(r"C:\Users\me\a.pdf"), "a.pdf");
        assert_eq!(pasted_file_name("a\n\u{0}b.png"), "ab.png");
        assert_eq!(pasted_file_name("  "), "file");
        assert_eq!(pasted_file_name("dir/"), "file");
        assert_eq!(pasted_file_name(".."), "file");
        assert_eq!(pasted_file_name(&"a".repeat(300)).len(), 255);
    }

    #[test]
    fn pasted_images_are_sent_as_images() {
        let name = pasted_file_name("image.png");
        let mime = mime_for(Path::new(&name));
        assert_eq!(media_kind(mime), (MediaKind::Image, MessageKind::Image));
    }

    #[test]
    fn the_saved_admin_key_stays_with_its_server() {
        let saved = EvolutionConfig {
            base_url: "https://evo.example.com".into(),
            instance_id: Some("u1".into()),
            instance_name: None,
        };
        assert!(saved_key_applies(
            Some(&saved),
            " https://evo.example.com/ "
        ));
        assert!(!saved_key_applies(
            Some(&saved),
            "https://other.example.com"
        ));
        assert!(!saved_key_applies(Some(&saved), "not a url"));
        assert!(!saved_key_applies(None, "https://evo.example.com"));
    }

    #[test]
    fn media_data_accepts_data_urls_and_bare_base64() {
        let (mime, bytes) =
            decode_media_data("data:image/jpeg;base64, aGk=\n", "image/png").unwrap();
        assert_eq!((mime, bytes), ("image/jpeg".to_owned(), b"hi".to_vec()));

        let (mime, bytes) = decode_media_data("aGk=", "image/png").unwrap();
        assert_eq!((mime, bytes), ("image/png".to_owned(), b"hi".to_vec()));

        let (mime, bytes) = decode_media_data("aGk", "image/png").unwrap();
        assert_eq!((mime, bytes), ("image/png".to_owned(), b"hi".to_vec()));
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn polls_need_a_question_and_two_to_twelve_different_options() {
        let (question, options) = poll_draft(
            "  Lunch\n today? ",
            &strings(&[" Yes ", "", "No", "Yes", "\t"]),
        )
        .unwrap();
        assert_eq!(question, "Lunch today?");
        assert_eq!(options, ["Yes", "No"]);

        let err = |question: &str, options: &[&str]| {
            poll_draft(question, &strings(options)).unwrap_err().message
        };
        assert_eq!(err(" ", &["Yes", "No"]), tr("Enter the poll's question."));
        assert_eq!(
            err(&"q".repeat(MAX_POLL_QUESTION + 1), &["Yes", "No"]),
            tr("Enter the poll's question.")
        );
        // Options that only differ in spacing are one.
        for options in [&["Yes"][..], &["Yes", " Yes "], &[]] {
            assert_eq!(
                err("Lunch?", options),
                tr("A poll needs 2 to 12 different options.")
            );
        }
        let many: Vec<String> = (0..=MAX_POLL_OPTIONS).map(|n| n.to_string()).collect();
        assert_eq!(
            poll_draft("Lunch?", &many).unwrap_err().message,
            tr("A poll needs 2 to 12 different options.")
        );
        assert!(poll_draft("Lunch?", &many[1..]).is_ok());
        assert_eq!(
            err("Lunch?", &["Yes", &"o".repeat(MAX_POLL_OPTION + 1)]),
            tr("A poll option is too long.")
        );
    }

    #[test]
    fn unsent_contacts_and_polls_are_sent_again_from_their_cards() {
        use crate::evolution::model::{ContactPhone, PollOption, SharedContact};
        let contact = |name: &str, numbers: &[&str]| Details::Contacts {
            contacts: vec![SharedContact {
                name: name.into(),
                organization: String::new(),
                phones: numbers
                    .iter()
                    .map(|number| ContactPhone {
                        number: (*number).into(),
                        jid: String::new(),
                    })
                    .collect(),
            }],
        };
        assert_eq!(
            contact_to_resend(Some(&contact("Ana", &["+55 11 98888-7777", "+1 2"]))),
            Some(("Ana".to_owned(), "5511988887777".to_owned()))
        );
        assert_eq!(contact_to_resend(Some(&contact("Ana", &[]))), None);
        assert_eq!(contact_to_resend(Some(&contact("", &["+5511"]))), None);
        assert_eq!(contact_to_resend(None), None);

        let poll = Details::Poll {
            options: ["Yes", "No"]
                .into_iter()
                .map(|name| PollOption {
                    name: name.into(),
                    votes: 0,
                    mine: false,
                    voters: Vec::new(),
                })
                .collect(),
            multiple: true,
            voters: 0,
        };
        assert_eq!(
            poll_to_resend(Some(&poll)),
            Some((vec!["Yes".to_owned(), "No".to_owned()], true))
        );
        assert_eq!(poll_to_resend(Some(&contact("Ana", &["+5511"]))), None);
    }

    #[test]
    fn shared_names_stay_on_one_line() {
        // A line break would start a new vCard property on the server.
        assert_eq!(one_line(" Ana\r\nTEL:1 \u{7}Silva "), "Ana TEL:1 Silva");
        assert_eq!(one_line("\n"), "");
    }

    #[test]
    fn quoted_text_is_cut_at_a_character_boundary() {
        assert_eq!(truncated("olá", 10), "olá");
        assert_eq!(truncated("olá", 3), "ol");
        assert_eq!(truncated("olá", 4), "olá");
        assert_eq!(truncated("", 4), "");
    }
}
