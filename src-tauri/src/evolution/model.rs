//! Evolution Go event payloads (whatsmeow types serialized with Go's
//! `encoding/json`) mapped to the chat domain. Unknown events and message
//! types are kept as `Other`/`Unsupported` instead of failing.

use chrono::DateTime;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// whatsmeow `ProtocolMessage` types.
const PROTOCOL_REVOKE: i64 = 0;
const PROTOCOL_EDIT: i64 = 14;
/// Fields that carry media bytes or credentials, dropped before storing.
const HEAVY_FIELDS: &[&str] = &["JPEGThumbnail", "jpegThumbnail", "base64", "mediaUrl"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MessageKind {
    Text,
    Image,
    Video,
    Audio,
    Document,
    Sticker,
    Location,
    Contact,
    Poll,
    /// A group event with a date.
    Event,
    /// An invitation to join a group.
    Invite,
    Unsupported,
}

impl MessageKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Image => "image",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Document => "document",
            Self::Sticker => "sticker",
            Self::Location => "location",
            Self::Contact => "contact",
            Self::Poll => "poll",
            Self::Event => "event",
            Self::Invite => "invite",
            Self::Unsupported => "unsupported",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "text" => Self::Text,
            "image" => Self::Image,
            "video" => Self::Video,
            "audio" => Self::Audio,
            "document" => Self::Document,
            "sticker" => Self::Sticker,
            "location" => Self::Location,
            "contact" => Self::Contact,
            "poll" => Self::Poll,
            "event" => Self::Event,
            "invite" => Self::Invite,
            _ => Self::Unsupported,
        }
    }

    /// Field of a media message proto, as `/message/downloadmedia` takes it.
    /// Drawn as a card read from the proto (see `details`).
    pub fn is_card(self) -> bool {
        matches!(
            self,
            Self::Location | Self::Contact | Self::Poll | Self::Event | Self::Invite
        )
    }

    pub fn media_field(self) -> Option<&'static str> {
        match self {
            Self::Image => Some("imageMessage"),
            Self::Video => Some("videoMessage"),
            Self::Audio => Some("audioMessage"),
            Self::Document => Some("documentMessage"),
            Self::Sticker => Some("stickerMessage"),
            _ => None,
        }
    }
}

/// Delivery state of our own messages, ordered so it only moves forward.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Status {
    /// In the outbox, not answered yet.
    Pending,
    /// The send timed out; it may or may not have gone out.
    Unknown,
    Failed,
    Sent,
    Delivered,
    Read,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Unknown => "unknown",
            Self::Failed => "failed",
            Self::Sent => "sent",
            Self::Delivered => "delivered",
            Self::Read => "read",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "pending" => Self::Pending,
            "unknown" => Self::Unknown,
            "failed" => Self::Failed,
            "delivered" => Self::Delivered,
            "read" => Self::Read,
            _ => Self::Sent,
        }
    }

    /// whatsmeow `WebMessageInfo.status` (history).
    fn from_web(status: i64) -> Self {
        match status {
            3 => Self::Delivered,
            4 | 5 => Self::Read,
            _ => Self::Sent,
        }
    }
}

/// The message a reply quotes, as the reply carried it.
#[derive(Debug, Clone, PartialEq)]
pub struct QuoteRef {
    pub id: String,
    pub participant: String,
    /// Kind of the quoted message (`Text` when the reply did not carry it).
    pub kind: MessageKind,
    /// Text, caption or document name of the quoted message, when carried.
    pub text: String,
}

/// The format of a business message, which decides how its buttons are
/// answered (`type` of `POST /message/buttonreply`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ReplyKind {
    Buttons,
    Template,
    Interactive,
    List,
}

impl ReplyKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Buttons => "buttons",
            Self::Template => "template",
            Self::Interactive => "interactive",
            Self::List => "list",
        }
    }
}

/// What answering a quick reply button or list row sends back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ButtonReply {
    pub kind: ReplyKind,
    /// The id the sender gave the button or row.
    pub id: String,
    /// Position of a template button.
    pub index: u32,
}

/// A button or list row shown under a business message. Links open, quick
/// replies answer and codes are copied; the rest are labels.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MessageButton {
    pub text: String,
    /// An `http(s)` link the button opens; empty otherwise.
    pub url: String,
    /// Set when choosing the button answers the message.
    #[serde(default)]
    pub reply: Option<ButtonReply>,
    /// The code the button copies (a coupon, a one-time password).
    #[serde(default)]
    pub copy: String,
    /// What a list row says under its title.
    #[serde(default)]
    pub description: String,
    /// Title of the list section the row is in.
    #[serde(default)]
    pub section: String,
}

/// A phone number of a shared contact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ContactPhone {
    /// The number as the card shows it.
    pub number: String,
    /// Its WhatsApp JID; empty when the card names none.
    pub jid: String,
}

/// One contact of a contact message, read from its vCard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SharedContact {
    pub name: String,
    pub organization: String,
    pub phones: Vec<ContactPhone>,
}

/// An option of a poll with the votes the store holds for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PollOption {
    pub name: String,
    pub votes: u32,
    /// We voted for it.
    pub mine: bool,
    /// Who voted for it, by display name; our own vote is not listed.
    pub voters: Vec<String>,
}

/// What a location, contact, poll, event or invitation shows besides the
/// message's `body` (the place, contact name, question, event or group name).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, rename = "MessageDetails")]
pub enum Details {
    Location {
        latitude: f64,
        longitude: f64,
        name: String,
        address: String,
        /// The sender's comment on a live location.
        caption: String,
        /// Shared live; only the phone follows it.
        live: bool,
        /// The sender's map picture, a JPEG in base64; empty without one.
        thumbnail: String,
    },
    Contacts {
        contacts: Vec<SharedContact>,
    },
    Poll {
        options: Vec<PollOption>,
        /// Several options may be chosen.
        multiple: bool,
        /// How many people voted.
        voters: u32,
    },
    Event {
        description: String,
        /// Name or address of where it happens.
        place: String,
        /// Unix seconds; 0 when unset.
        #[ts(type = "number")]
        starts: i64,
        #[ts(type = "number")]
        ends: i64,
        canceled: bool,
        /// The `https` link of its WhatsApp call; empty without one.
        call: String,
    },
    Invite {
        caption: String,
        /// Unix seconds after which the invitation no longer works; 0 when
        /// unset.
        #[ts(type = "number")]
        expires: i64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub id: String,
    pub chat: String,
    pub sender: String,
    pub from_me: bool,
    /// Unix seconds.
    pub ts: i64,
    pub kind: MessageKind,
    /// Text, the caption of media, the text of a business message, the
    /// place of a location, the name of a contact, event or invited group, or
    /// the question of a poll.
    pub body: String,
    pub file_name: String,
    pub mime: String,
    pub buttons: Vec<MessageButton>,
    pub push_name: String,
    pub quote: Option<QuoteRef>,
    pub status: Status,
    /// The proto message without thumbnails, for `/message/downloadmedia`.
    pub raw: Value,
}

// Nearly every change is a new message, so boxing it would only add an
// allocation per message.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    New(Message),
    /// An empty emoji removes the sender's reaction.
    Reaction {
        chat: String,
        target: String,
        sender: String,
        emoji: String,
    },
    Edit {
        chat: String,
        target: String,
        body: String,
    },
    Revoke {
        chat: String,
        target: String,
    },
    /// The phone names one contact by this LID and this phone JID; it comes
    /// before the change of the event that revealed it.
    Alias {
        lid: String,
        pn: String,
    },
    /// Someone voted in the poll `poll`. The vote is encrypted: the server
    /// decrypts it and serves the poll's votes (`GET /polls/{id}/results`).
    PollUpdate {
        chat: String,
        poll: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Receipt {
    pub chat: String,
    pub ids: Vec<String>,
    /// Our own read receipt from another device.
    pub read_self: bool,
    pub status: Status,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct HistoryChat {
    pub jid: String,
    pub name: String,
    pub unread: i64,
    pub ts: i64,
    pub messages: Vec<Change>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct History {
    pub chats: Vec<HistoryChat>,
    pub push_names: Vec<(String, String)>,
    /// `(LID, phone JID)` pairs: the phone names a chat by either.
    pub lid_map: Vec<(String, String)>,
    /// Older messages asked for by the user; the unread counts are stale.
    pub on_demand: bool,
    pub progress: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Link {
    Connected,
    Disconnected,
    LoggedOut,
    Banned,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Changes(Vec<Change>),
    Receipt(Receipt),
    /// `composing`, `recording` or `paused` in a chat.
    Typing {
        chat: String,
        sender: String,
        state: String,
    },
    Presence {
        jid: String,
        online: bool,
    },
    History(History),
    Qr {
        image: String,
        code: String,
    },
    /// Pairing state changed (pair success, passkey stages).
    Pairing,
    Link(Link),
    PushName {
        jid: String,
        name: String,
    },
    Picture {
        jid: String,
    },
    Other,
}

fn str_at<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn bool_at(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn int_at(value: &Value, key: &str) -> i64 {
    match value.get(key) {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(s)) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

fn rfc3339(value: &str) -> i64 {
    DateTime::parse_from_rfc3339(value)
        .map(|t| t.timestamp())
        .unwrap_or(0)
}

/// Message fields whose thumbnail is the map the sender saw.
const MAPS: &[&str] = &["locationMessage", "liveLocationMessage"];

/// The longest map thumbnail kept, in base64 characters.
const MAX_MAP_THUMBNAIL: usize = 96 * 1024;

/// Drop thumbnails and inline media recursively. A location keeps its
/// thumbnail: it is small and the only picture of the place.
pub fn strip_heavy(value: &mut Value) {
    strip(value, false);
}

fn strip(value: &mut Value, map: bool) {
    match value {
        Value::Object(fields) => {
            let thumbnail = fields
                .get("JPEGThumbnail")
                .filter(|t| map && t.as_str().is_some_and(|t| t.len() <= MAX_MAP_THUMBNAIL))
                .cloned();
            for field in HEAVY_FIELDS {
                fields.remove(*field);
            }
            if let Some(thumbnail) = thumbnail {
                fields.insert("JPEGThumbnail".to_owned(), thumbnail);
            }
            for (key, inner) in fields.iter_mut() {
                strip(inner, MAPS.contains(&key.as_str()));
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| strip(item, false)),
        _ => {}
    }
}

/// Remove whatsmeow wrappers that hold the real message in `.message`.
fn unwrap(message: &Value) -> &Value {
    const WRAPPERS: &[&str] = &[
        "ephemeralMessage",
        "viewOnceMessage",
        "viewOnceMessageV2",
        "viewOnceMessageV2Extension",
        "documentWithCaptionMessage",
        "editedMessage",
        "deviceSentMessage",
        // A photo or video of an album.
        "associatedChildMessage",
        // A poll in a format newer than this proto.
        "pollCreationMessageV4",
    ];
    let mut current = message;
    for _ in 0..4 {
        let inner = WRAPPERS
            .iter()
            .find_map(|w| current.get(*w).and_then(|v| v.get("message")));
        match inner {
            Some(inner) => current = inner,
            None => break,
        }
    }
    current
}

/// Message fields that hold their content directly.
const PLAIN: &[(&str, MessageKind)] = &[
    ("imageMessage", MessageKind::Image),
    ("videoMessage", MessageKind::Video),
    // A round video note.
    ("ptvMessage", MessageKind::Video),
    ("audioMessage", MessageKind::Audio),
    ("documentMessage", MessageKind::Document),
    ("stickerMessage", MessageKind::Sticker),
    ("locationMessage", MessageKind::Location),
    ("liveLocationMessage", MessageKind::Location),
    ("contactMessage", MessageKind::Contact),
    ("contactsArrayMessage", MessageKind::Contact),
    ("eventMessage", MessageKind::Event),
    ("groupInviteMessage", MessageKind::Invite),
    ("extendedTextMessage", MessageKind::Text),
];

/// Polls, as each WhatsApp version creates them.
const POLLS: &[&str] = &[
    "pollCreationMessage",
    "pollCreationMessageV2",
    "pollCreationMessageV3",
    "pollCreationMessageV5",
    "pollCreationMessageV6",
];

/// Messages that only change another one: a vote in a poll, and an answer to
/// an event's invitation, which only its host's phone reads.
const UPDATES: &[&str] = &["pollUpdateMessage", "encEventResponseMessage"];

/// Answers to business buttons and lists, shown as the chosen text:
/// `(field, object holding the text or "" for the field itself, key)`.
const ANSWERS: &[(&str, &str, &str)] = &[
    ("buttonsResponseMessage", "Response", "SelectedDisplayText"),
    ("listResponseMessage", "", "title"),
    ("templateButtonReplyMessage", "", "selectedDisplayText"),
    ("interactiveResponseMessage", "body", "text"),
];

/// What an unwrapped message proto shows.
struct Content<'a> {
    kind: MessageKind,
    /// Text, caption, place, contact, event or group name, business text or
    /// poll question.
    body: String,
    /// The media proto, in the field `kind.media_field()` names.
    media: Option<&'a Value>,
    /// The object whose `contextInfo` names the message it answers.
    context: &'a Value,
    buttons: Vec<MessageButton>,
    /// An album's opening message: it only announces the photos and videos
    /// that follow as messages of their own.
    album: bool,
}

impl<'a> Content<'a> {
    fn new(kind: MessageKind, body: impl Into<String>, context: &'a Value) -> Self {
        Self {
            kind,
            body: body.into(),
            media: None,
            context,
            buttons: Vec::new(),
            album: false,
        }
    }

    fn file_name(&self) -> &'a str {
        self.media.map_or("", |m| str_at(m, "fileName"))
    }

    fn mime(&self) -> &'a str {
        self.media.map_or("", |m| str_at(m, "mimetype"))
    }
}

fn items<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    value
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// `value.<field>.text`.
fn text_in<'a>(value: &'a Value, field: &str) -> &'a str {
    value.get(field).map_or("", |v| str_at(v, "text"))
}

/// Title, text and footer of a business message, as paragraphs.
fn paragraphs(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn is_web_link(url: &str) -> bool {
    let scheme = url.split_once("://").map(|(s, _)| s.to_ascii_lowercase());
    matches!(scheme.as_deref(), Some("http" | "https"))
}

/// A button labeled `text` that opens `url` when it is a web link.
fn button(text: &str, url: &str) -> Option<MessageButton> {
    let text = text.trim();
    (!text.is_empty()).then(|| MessageButton {
        text: text.to_owned(),
        url: if is_web_link(url) {
            url.to_owned()
        } else {
            String::new()
        },
        ..MessageButton::default()
    })
}

/// A button labeled `text` that answers the message with `id`; a label when
/// the sender gave it no id.
fn reply_button(text: &str, kind: ReplyKind, id: &str, index: i64) -> Option<MessageButton> {
    let reply = (!id.is_empty()).then(|| ButtonReply {
        kind,
        id: id.to_owned(),
        index: u32::try_from(index).unwrap_or(0),
    });
    button(text, "").map(|button| MessageButton { reply, ..button })
}

/// A `HydratedButton`, a Go oneof: `UrlButton`, `QuickReplyButton` or
/// `CallButton`.
fn hydrated_button(item: &Value) -> Option<MessageButton> {
    let (kind, inner) = item.get("HydratedButton")?.as_object()?.iter().next()?;
    let text = str_at(inner, "displayText");
    match kind.as_str() {
        "UrlButton" => button(text, str_at(inner, "URL")),
        "QuickReplyButton" => reply_button(
            text,
            ReplyKind::Template,
            str_at(inner, "ID"),
            int_at(item, "index"),
        ),
        _ => button(text, ""),
    }
}

/// A native flow button; its label, link and id are in `buttonParamsJSON`.
fn flow_button(item: &Value) -> Option<MessageButton> {
    let params: Value = serde_json::from_str(str_at(item, "buttonParamsJSON")).ok()?;
    let label = match str_at(&params, "display_text") {
        "" => str_at(&params, "flow_cta"),
        text => text,
    };
    if str_at(item, "name") == "quick_reply" {
        return reply_button(label, ReplyKind::Interactive, str_at(&params, "id"), 0);
    }
    match str_at(&params, "copy_code") {
        "" => button(label, str_at(&params, "url")),
        code => button(label, "").map(|button| MessageButton {
            copy: code.to_owned(),
            ..button
        }),
    }
}

/// `ButtonsMessage.Button.Type` of a button that opens a native flow.
const BUTTON_NATIVE_FLOW: i64 = 2;

/// A button of a `ButtonsMessage`.
fn plain_button(item: &Value) -> Option<MessageButton> {
    let text = str_at(item.get("buttonText")?, "displayText");
    if int_at(item, "type") == BUTTON_NATIVE_FLOW {
        return button(text, "");
    }
    reply_button(text, ReplyKind::Buttons, str_at(item, "buttonID"), 0)
}

fn unescape_vcard(value: &str) -> String {
    value
        .replace("\\n", " ")
        .replace("\\N", " ")
        .replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\\\", "\\")
}

/// The JID of a `waid` vCard parameter, when it is a phone number.
fn waid_jid(waid: &str) -> String {
    let digits = waid.trim();
    if (7..=15).contains(&digits.len()) && digits.chars().all(|c| c.is_ascii_digit()) {
        format!("{digits}@s.whatsapp.net")
    } else {
        String::new()
    }
}

/// The contact of a vCard; `display_name` is the name the message gave it.
fn shared_contact(display_name: &str, vcard: &str) -> SharedContact {
    let mut contact = SharedContact {
        name: display_name.trim().to_owned(),
        organization: String::new(),
        phones: Vec::new(),
    };
    for line in vcard.lines() {
        let Some((head, value)) = line.trim().split_once(':') else {
            continue;
        };
        let value = unescape_vcard(value.trim());
        let mut params = head.split(';');
        // Address books group properties: `item1.TEL`.
        let property = params.next().unwrap_or_default();
        let property = property.rsplit('.').next().unwrap_or_default();
        match property.to_ascii_uppercase().as_str() {
            "FN" if contact.name.is_empty() => contact.name = value,
            "ORG" if contact.organization.is_empty() => {
                contact.organization = value
                    .split(';')
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
            }
            "TEL" if !value.is_empty() => {
                let jid = params
                    .filter_map(|param| param.split_once('='))
                    .find(|(key, _)| key.eq_ignore_ascii_case("waid"))
                    .map(|(_, waid)| waid_jid(waid))
                    .unwrap_or_default();
                let number = if value.chars().all(|c| c.is_ascii_digit()) {
                    format!("+{value}")
                } else {
                    value
                };
                if !contact.phones.iter().any(|phone| phone.number == number) {
                    contact.phones.push(ContactPhone { number, jid });
                }
            }
            _ => {}
        }
    }
    contact
}

/// The vCard `POST /send/contact` builds for a name and a phone number,
/// which the outbox copy of a sent contact shows.
pub fn vcard(name: &str, phone: &str) -> String {
    format!(
        "BEGIN:VCARD\nVERSION:3.0\nFN:{name}\nTEL;type=CELL;type=VOICE;waid={phone}:{phone}\nEND:VCARD"
    )
}

/// The hash a vote names an option by: SHA-256 of its name, in hex.
pub fn option_hash(name: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(name.as_bytes()))
}

/// A business message whose kind and media come from its header, a Go
/// oneof whose media fields are capitalized.
fn with_header<'a>(
    header: &'a Value,
    body: String,
    buttons: Vec<MessageButton>,
    context: &'a Value,
) -> Content<'a> {
    let media = [
        ("ImageMessage", MessageKind::Image),
        ("VideoMessage", MessageKind::Video),
        ("DocumentMessage", MessageKind::Document),
    ]
    .into_iter()
    .find_map(|(field, kind)| {
        header
            .get(field)
            .filter(|m| m.is_object())
            .map(|m| (kind, m))
    });
    Content {
        kind: media.map_or(MessageKind::Text, |(kind, _)| kind),
        media: media.map(|(_, m)| m),
        buttons,
        ..Content::new(MessageKind::Text, body, context)
    }
}

/// An `InteractiveMessage`, alone or inside a template.
fn interactive(message: &Value) -> Content<'_> {
    let header = message.get("header").unwrap_or(&Value::Null);
    let body = paragraphs(&[
        str_at(header, "title"),
        text_in(message, "body"),
        text_in(message, "footer"),
    ]);
    let buttons = message
        .get("InteractiveMessage")
        .and_then(|m| m.get("NativeFlowMessage"))
        .map(|flow| items(flow, "buttons").filter_map(flow_button).collect())
        .unwrap_or_default();
    with_header(
        header.get("Media").unwrap_or(&Value::Null),
        body,
        buttons,
        message,
    )
}

/// Read an unwrapped message proto.
fn content(message: &Value) -> Content<'_> {
    if let Some((kind, inner)) = PLAIN
        .iter()
        .find_map(|&(field, kind)| message.get(field).map(|inner| (kind, inner)))
    {
        let body = match kind {
            // A live location has no place, only the sender's comment.
            MessageKind::Location => [
                str_at(inner, "name"),
                str_at(inner, "address"),
                str_at(inner, "caption"),
            ]
            .into_iter()
            .find(|text| !text.is_empty())
            .unwrap_or_default(),
            MessageKind::Contact => str_at(inner, "displayName"),
            MessageKind::Event => str_at(inner, "name"),
            MessageKind::Invite => str_at(inner, "groupName"),
            MessageKind::Text => str_at(inner, "text"),
            _ => str_at(inner, "caption"),
        };
        return Content {
            media: kind.media_field().map(|_| inner),
            ..Content::new(kind, body, inner)
        };
    }
    if let Some(text) = message.get("conversation").and_then(Value::as_str) {
        return Content::new(MessageKind::Text, text, &Value::Null);
    }
    if let Some(template) = message.get("templateMessage") {
        let format = template.get("Format").unwrap_or(&Value::Null);
        let rows = template
            .get("hydratedTemplate")
            .filter(|t| t.is_object())
            .or_else(|| format.get("HydratedFourRowTemplate"));
        if let Some(rows) = rows {
            let title = rows.get("Title").unwrap_or(&Value::Null);
            let body = paragraphs(&[
                str_at(title, "HydratedTitleText"),
                str_at(rows, "hydratedContentText"),
                str_at(rows, "hydratedFooterText"),
            ]);
            let buttons = items(rows, "hydratedButtons")
                .filter_map(hydrated_button)
                .collect();
            return with_header(title, body, buttons, template);
        }
        if let Some(inner) = format.get("InteractiveMessageTemplate") {
            return interactive(inner);
        }
    }
    if let Some(inner) = message.get("interactiveMessage") {
        return interactive(inner);
    }
    if let Some(inner) = message.get("buttonsMessage") {
        let header = inner.get("Header").unwrap_or(&Value::Null);
        let body = paragraphs(&[
            str_at(header, "Text"),
            str_at(inner, "contentText"),
            str_at(inner, "footerText"),
        ]);
        let buttons = items(inner, "buttons").filter_map(plain_button).collect();
        return with_header(header, body, buttons, inner);
    }
    if let Some(inner) = message.get("listMessage") {
        let body = paragraphs(&[
            str_at(inner, "title"),
            str_at(inner, "description"),
            str_at(inner, "footerText"),
        ]);
        return Content {
            buttons: items(inner, "sections")
                .flat_map(|section| items(section, "rows").map(move |row| (section, row)))
                .filter_map(|(section, row)| {
                    let button = reply_button(
                        str_at(row, "title"),
                        ReplyKind::List,
                        str_at(row, "rowID"),
                        0,
                    )?;
                    Some(MessageButton {
                        description: str_at(row, "description").trim().to_owned(),
                        section: str_at(section, "title").trim().to_owned(),
                        ..button
                    })
                })
                .collect(),
            ..Content::new(MessageKind::Text, body, inner)
        };
    }
    if let Some(poll) = POLLS.iter().find_map(|f| message.get(*f)) {
        return Content::new(MessageKind::Poll, str_at(poll, "name"), poll);
    }
    for &(field, holder, key) in ANSWERS {
        if let Some(inner) = message.get(field) {
            let holder = match holder {
                "" => inner,
                holder => inner.get(holder).unwrap_or(&Value::Null),
            };
            return Content::new(MessageKind::Text, str_at(holder, key), inner);
        }
    }
    if let Some(album) = message.get("albumMessage") {
        // Quoted as the media it holds.
        let kind = if int_at(album, "expectedImageCount") > 0 {
            MessageKind::Image
        } else {
            MessageKind::Video
        };
        return Content {
            album: true,
            ..Content::new(kind, "", album)
        };
    }
    Content::new(MessageKind::Unsupported, "", &Value::Null)
}

/// The quote of a message, from the `contextInfo` of its content.
fn quote_in(context: &Value) -> Option<QuoteRef> {
    let ctx = context
        .get("contextInfo")
        .filter(|ctx| !str_at(ctx, "stanzaID").is_empty())?;
    let (kind, text) = match ctx.get("quotedMessage") {
        Some(quoted) => {
            let quoted = content(unwrap(quoted));
            let text = if quoted.body.is_empty() && quoted.kind == MessageKind::Document {
                quoted.file_name().to_owned()
            } else {
                quoted.body
            };
            (quoted.kind, text)
        }
        None => (MessageKind::Text, String::new()),
    };
    Some(QuoteRef {
        id: str_at(ctx, "stanzaID").to_owned(),
        participant: str_at(ctx, "participant").to_owned(),
        kind,
        text,
    })
}

/// The quote of a stored message proto (`Message::raw`).
pub fn quote_of_raw(raw: &Value) -> Option<QuoteRef> {
    quote_in(content(unwrap(raw)).context)
}

/// The forwarding score WhatsApp marks as "forwarded many times".
pub const FORWARDED_MANY: u32 = 5;

/// What the context of a stored message proto says about it: how often it
/// was forwarded (0 when it was not, at least 1 otherwise) and the JIDs its
/// text mentions as `@user`.
pub fn context_of_raw(raw: &Value) -> (u32, Vec<String>) {
    let content = content(unwrap(raw));
    let Some(context) = content.context.get("contextInfo") else {
        return (0, Vec::new());
    };
    let score = u32::try_from(int_at(context, "forwardingScore")).unwrap_or(0);
    let forwarded = if bool_at(context, "isForwarded") {
        score.max(1)
    } else {
        0
    };
    let mentions = items(context, "mentionedJID")
        .filter_map(Value::as_str)
        .map(bare_jid)
        .filter(|jid| jid.contains('@'))
        .collect();
    (forwarded, mentions)
}

/// What a stored message proto (`Message::raw`) shows, read again.
pub struct Shown {
    pub kind: MessageKind,
    pub body: String,
    pub file_name: String,
    pub mime: String,
    pub buttons: Vec<MessageButton>,
    /// Not kept as a message: an album's opening message, a poll vote or an
    /// answer to an event.
    pub skipped: bool,
}

pub fn shown(raw: &Value) -> Shown {
    let message = unwrap(raw);
    let content = content(message);
    Shown {
        file_name: content.file_name().to_owned(),
        mime: content.mime().to_owned(),
        kind: content.kind,
        body: content.body,
        buttons: content.buttons,
        skipped: content.album || UPDATES.iter().any(|field| message.get(*field).is_some()),
    }
}

/// What a stored message proto (`Message::raw`) shows as a card: a place,
/// contacts, a poll without its votes, an event or a group invitation.
pub fn details(raw: &Value) -> Option<Details> {
    let message = unwrap(raw);
    let text = |inner: &Value, key: &str| str_at(inner, key).trim().to_owned();
    if let Some((inner, live)) = MAPS
        .iter()
        .find_map(|&field| Some((message.get(field)?, field == "liveLocationMessage")))
    {
        return Some(Details::Location {
            latitude: inner.get("degreesLatitude")?.as_f64()?,
            longitude: inner.get("degreesLongitude")?.as_f64()?,
            name: text(inner, "name"),
            address: text(inner, "address"),
            caption: match text(inner, "caption") {
                caption if caption.is_empty() => text(inner, "comment"),
                caption => caption,
            },
            live: live || bool_at(inner, "isLive"),
            thumbnail: str_at(inner, "JPEGThumbnail").to_owned(),
        });
    }
    if let Some(inner) = message.get("contactMessage") {
        return Some(Details::Contacts {
            contacts: vec![shared_contact(
                str_at(inner, "displayName"),
                str_at(inner, "vcard"),
            )],
        });
    }
    if let Some(inner) = message.get("contactsArrayMessage") {
        return Some(Details::Contacts {
            contacts: items(inner, "contacts")
                .map(|c| shared_contact(str_at(c, "displayName"), str_at(c, "vcard")))
                .collect(),
        });
    }
    if let Some(poll) = POLLS.iter().find_map(|f| message.get(*f)) {
        return Some(Details::Poll {
            options: items(poll, "options")
                .map(|o| str_at(o, "optionName"))
                .filter(|name| !name.is_empty())
                .map(|name| PollOption {
                    name: name.to_owned(),
                    votes: 0,
                    mine: false,
                    voters: Vec::new(),
                })
                .collect(),
            multiple: int_at(poll, "selectableOptionsCount") != 1,
            voters: 0,
        });
    }
    if let Some(event) = message.get("eventMessage") {
        let place = event.get("location").unwrap_or(&Value::Null);
        return Some(Details::Event {
            description: text(event, "description"),
            place: match text(place, "name") {
                name if name.is_empty() => text(place, "address"),
                name => name,
            },
            starts: int_at(event, "startTime"),
            ends: int_at(event, "endTime"),
            canceled: bool_at(event, "isCanceled"),
            call: Some(str_at(event, "joinLink"))
                .filter(|link| link.to_ascii_lowercase().starts_with("https://"))
                .unwrap_or_default()
                .to_owned(),
        });
    }
    if let Some(invite) = message.get("groupInviteMessage") {
        return Some(Details::Invite {
            caption: text(invite, "caption"),
            expires: int_at(invite, "inviteExpiration"),
        });
    }
    None
}

/// A vote of a poll as the server holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollVote {
    pub voter: String,
    /// Hashes of the options chosen (see `option_hash`); none when the vote
    /// was withdrawn.
    pub options: Vec<String>,
    /// Unix seconds.
    pub ts: i64,
}

/// The votes of `GET /polls/{id}/results`.
pub fn poll_votes(results: &Value) -> Vec<PollVote> {
    items(results, "votes")
        .filter_map(|vote| {
            let voter = bare_jid(str_at(vote, "voterJid"));
            (!voter.is_empty()).then(|| PollVote {
                voter,
                options: items(vote, "selectedOptions")
                    .filter_map(Value::as_str)
                    .filter(|hash| !hash.is_empty())
                    .map(str::to_ascii_lowercase)
                    .collect(),
                ts: rfc3339(str_at(vote, "votedAt")),
            })
        })
        .collect()
}

/// What an audio message shows before it is downloaded.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AudioInfo {
    /// Duration; 0 when the sender did not say.
    pub seconds: u32,
    /// WhatsApp's waveform: one loudness byte (0–100) per bar, usually 64.
    pub waveform: Vec<u8>,
    /// Recorded as a voice message (push to talk), not attached as a file.
    pub voice: bool,
}

/// The duration, waveform and voice flag of an audio message proto.
pub fn audio_info(raw: &Value) -> Option<AudioInfo> {
    use base64::Engine as _;
    let content = content(unwrap(raw));
    let media = content
        .media
        .filter(|_| content.kind == MessageKind::Audio)?;
    Some(AudioInfo {
        seconds: u32::try_from(int_at(media, "seconds")).unwrap_or(0),
        waveform: base64::engine::general_purpose::STANDARD
            .decode(str_at(media, "waveform"))
            .unwrap_or_default(),
        voice: bool_at(media, "PTT"),
    })
}

/// The media of a stored message proto as `/message/downloadmedia` takes
/// it (`{"imageMessage": …}`), when the server can fetch it. Most media has
/// a `directPath`; view-once and older messages can carry only the CDN `URL`.
/// Static WhatsApp announcements expose neither field and stay unavailable.
pub fn media_message(raw: &Value) -> Option<Value> {
    let content = content(unwrap(raw));
    let media = content.media.filter(|m| {
        !str_at(m, "directPath").is_empty()
            || !str_at(m, "URL").is_empty()
            || !str_at(m, "url").is_empty()
    })?;
    let mut message = serde_json::Map::new();
    message.insert(content.kind.media_field()?.to_owned(), media.clone());
    Some(Value::Object(message))
}

/// MIME type carried by a stored media message, used when an older cache is
/// missing its sidecar type file or a server returns bare base64.
pub fn media_mime(raw: &Value) -> &str {
    content(unwrap(raw)).mime()
}

struct Envelope<'a> {
    id: &'a str,
    chat: &'a str,
    sender: &'a str,
    from_me: bool,
    ts: i64,
    push_name: &'a str,
    status: Status,
}

fn parse_body(env: Envelope<'_>, message: &Value) -> Option<Change> {
    let message = unwrap(message);
    // The store keys chats, senders and LIDs by the bare JID: a contact
    // writing from several devices is one person.
    let chat = bare_jid(env.chat);
    let sender = bare_jid(env.sender);
    if let Some(protocol) = message.get("protocolMessage") {
        let target = protocol
            .get("key")
            .map(|k| str_at(k, "ID"))
            .unwrap_or("")
            .to_owned();
        return match int_at(protocol, "type") {
            PROTOCOL_REVOKE if !target.is_empty() => Some(Change::Revoke { chat, target }),
            PROTOCOL_EDIT if !target.is_empty() => Some(Change::Edit {
                chat,
                target,
                body: protocol
                    .get("editedMessage")
                    .map(|edited| content(unwrap(edited)).body)
                    .unwrap_or_default(),
            }),
            // History sync notices, key shares, ephemeral settings, …
            _ => None,
        };
    }
    if let Some(reaction) = message.get("reactionMessage") {
        let key = reaction.get("key").cloned().unwrap_or_default();
        let target = str_at(&key, "ID").to_owned();
        return (!target.is_empty()).then(|| Change::Reaction {
            chat,
            target,
            sender: if env.from_me { String::new() } else { sender },
            emoji: str_at(reaction, "text").to_owned(),
        });
    }
    if let Some(update) = message.get("pollUpdateMessage") {
        let poll = update
            .get("pollCreationMessageKey")
            .map_or("", |key| str_at(key, "ID"));
        return (!poll.is_empty()).then(|| Change::PollUpdate {
            chat,
            poll: poll.to_owned(),
        });
    }
    if UPDATES.iter().any(|field| message.get(*field).is_some()) {
        return None;
    }
    // A bare group key share, possibly with its envelope's context info.
    if message.get("senderKeyDistributionMessage").is_some()
        && message.as_object()?.keys().all(|k| {
            matches!(
                k.as_str(),
                "senderKeyDistributionMessage" | "messageContextInfo"
            )
        })
    {
        return None;
    }

    let content = content(message);
    if content.album {
        return None;
    }
    let quote = quote_in(content.context);
    let (file_name, mime) = (content.file_name().to_owned(), content.mime().to_owned());
    let mut raw = message.clone();
    strip_heavy(&mut raw);
    Some(Change::New(Message {
        id: env.id.to_owned(),
        chat,
        sender,
        from_me: env.from_me,
        ts: env.ts,
        kind: content.kind,
        body: content.body,
        file_name,
        mime,
        buttons: content.buttons,
        push_name: env.push_name.to_owned(),
        quote,
        status: env.status,
        raw,
    }))
}

/// `jid` without its device and agent (`5511.0:83@s.whatsapp.net` →
/// `5511@s.whatsapp.net`).
pub fn bare_jid(jid: &str) -> String {
    match jid.split_once('@') {
        Some((user, server)) => {
            let user = user.split([':', '.']).next().unwrap_or(user);
            format!("{user}@{server}")
        }
        None => jid.to_owned(),
    }
}

/// `(LID, phone JID)` when `a` and `b` are one of each.
fn lid_pair(a: &str, b: &str) -> Option<(String, String)> {
    let (a, b) = (bare_jid(a), bare_jid(b));
    if is_lid(&a) && is_phone(&b) {
        Some((a, b))
    } else if is_lid(&b) && is_phone(&a) {
        Some((b, a))
    } else {
        None
    }
}

/// The LID ↔ phone pairs a live `MessageInfo` reveals: the sender and its
/// `SenderAlt`, and in a one-to-one chat the other party under both
/// (`RecipientAlt` for our own messages).
fn live_aliases(info: &Value, chat: &str, from_me: bool) -> Vec<Change> {
    let mut pairs = vec![lid_pair(str_at(info, "Sender"), str_at(info, "SenderAlt"))];
    if chat.ends_with("@s.whatsapp.net") || chat.ends_with("@lid") {
        let alt = if from_me { "RecipientAlt" } else { "SenderAlt" };
        pairs.push(lid_pair(chat, str_at(info, alt)));
    }
    let mut aliases: Vec<Change> = Vec::new();
    for (lid, pn) in pairs.into_iter().flatten() {
        let alias = Change::Alias { lid, pn };
        if !aliases.contains(&alias) {
            aliases.push(alias);
        }
    }
    aliases
}

/// A live `Message`/`SendMessage` event (`data.Info` + `data.Message`).
fn parse_live_message(data: &Value) -> Vec<Change> {
    let Some(info) = data.get("Info") else {
        return Vec::new();
    };
    let id = str_at(info, "ID");
    let from_me = bool_at(info, "IsFromMe");
    let mut chat = str_at(info, "Chat").to_owned();
    if is_broadcast(&chat) {
        // A broadcast list message belongs to the chat with its sender, as
        // on the phone. Statuses and our own sends to a list have no chat.
        let sender = bare_jid(str_at(info, "Sender"));
        if chat == STATUS_BROADCAST || from_me || !(is_phone(&sender) || is_lid(&sender)) {
            return Vec::new();
        }
        chat = sender;
    }
    if id.is_empty() || chat.is_empty() {
        return Vec::new();
    }
    let chat = chat.as_str();
    let mut changes = live_aliases(info, chat, from_me);
    let body = data.get("Message").and_then(|message| {
        parse_body(
            Envelope {
                id,
                chat,
                sender: str_at(info, "Sender"),
                from_me,
                ts: rfc3339(str_at(info, "Timestamp")),
                push_name: str_at(info, "PushName"),
                status: Status::Sent,
            },
            message,
        )
    });
    changes.extend(body);
    changes
}

/// `HistorySync.syncType` of a sync the user asked for.
const ON_DEMAND_SYNC: i64 = 6;

pub fn is_lid(jid: &str) -> bool {
    jid.strip_suffix("@lid")
        .is_some_and(|user| !user.is_empty())
}

pub fn is_phone(jid: &str) -> bool {
    jid.strip_suffix("@s.whatsapp.net")
        .is_some_and(|number| !number.is_empty())
}

/// The status feed, which is not a chat.
const STATUS_BROADCAST: &str = "status@broadcast";

/// A broadcast list (`<creation time>@broadcast`) or the status feed.
pub fn is_broadcast(jid: &str) -> bool {
    jid.ends_with("@broadcast")
}

/// One `WebMessageInfo` of a HistorySync conversation.
fn parse_web_message(chat: &str, item: &Value) -> Option<Change> {
    let info = item.get("message")?;
    let key = info.get("key")?;
    let from_me = bool_at(key, "fromMe");
    let participant = match str_at(key, "participant") {
        "" => str_at(info, "participant"),
        p => p,
    };
    let sender = if participant.is_empty() && !from_me {
        chat
    } else {
        participant
    };
    parse_body(
        Envelope {
            id: str_at(key, "ID"),
            chat,
            sender,
            from_me,
            ts: int_at(info, "messageTimestamp"),
            push_name: str_at(info, "pushName"),
            status: Status::from_web(int_at(info, "status")),
        },
        info.get("message")?,
    )
}

fn parse_history(data: &Value) -> History {
    let sync = data.get("Data").unwrap_or(data);
    let chats = sync
        .get("conversations")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|conv| {
                    let jid = str_at(conv, "ID");
                    // The phone keeps what a list delivered in the chat
                    // with its sender; a list of ours is not a chat.
                    if jid.is_empty() || is_broadcast(jid) {
                        return None;
                    }
                    let messages = conv
                        .get("messages")
                        .and_then(Value::as_array)
                        .map(|m| m.iter().filter_map(|i| parse_web_message(jid, i)).collect())
                        .unwrap_or_default();
                    Some(HistoryChat {
                        jid: jid.to_owned(),
                        name: str_at(conv, "name").to_owned(),
                        unread: int_at(conv, "unreadCount"),
                        ts: int_at(conv, "conversationTimestamp"),
                        messages,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let push_names = sync
        .get("pushnames")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|p| {
                    let (jid, name) = (str_at(p, "ID"), str_at(p, "pushname"));
                    (!jid.is_empty() && !name.is_empty()).then(|| (bare_jid(jid), name.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut lid_map: Vec<(String, String)> = sync
        .get("phoneNumberToLidMappings")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|m| {
                    (
                        str_at(m, "lidJID").to_owned(),
                        str_at(m, "pnJID").to_owned(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    if let Some(list) = sync.get("conversations").and_then(Value::as_array) {
        for conv in list {
            let (lid, pn) = match str_at(conv, "ID") {
                id if id.ends_with("@lid") => (id, str_at(conv, "pnJID")),
                id => (str_at(conv, "lidJID"), id),
            };
            lid_map.push((lid.to_owned(), pn.to_owned()));
        }
    }
    // One pair per LID; the explicit mappings come first and win.
    let mut seen = std::collections::HashSet::new();
    lid_map.retain(|(lid, pn)| is_lid(lid) && is_phone(pn) && seen.insert(lid.clone()));
    History {
        chats,
        push_names,
        lid_map,
        on_demand: int_at(sync, "syncType") == ON_DEMAND_SYNC,
        progress: sync.get("progress").and_then(Value::as_i64),
    }
}

/// Parse `{event, data, state?}`; the caller already checked the instance.
pub fn parse(payload: &Value) -> Event {
    let data = payload.get("data").unwrap_or(&Value::Null);
    let state = str_at(payload, "state");
    match str_at(payload, "event") {
        "Message" | "SendMessage" => Event::Changes(parse_live_message(data)),
        "Receipt" => {
            let ids = data
                .get("MessageIDs")
                .and_then(Value::as_array)
                .map(|ids| {
                    ids.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let kind = match state {
                "" => str_at(data, "Type"),
                s => s,
            };
            let (status, read_self) = match kind {
                "Read" | "read" => (Status::Read, false),
                "ReadSelf" | "read-self" => (Status::Read, true),
                "Delivered" | "" => (Status::Delivered, false),
                _ => return Event::Other,
            };
            Event::Receipt(Receipt {
                chat: bare_jid(str_at(data, "Chat")),
                ids,
                read_self,
                status,
            })
        }
        "ChatPresence" => Event::Typing {
            chat: bare_jid(str_at(data, "Chat")),
            sender: bare_jid(str_at(data, "Sender")),
            state: match (str_at(data, "State"), str_at(data, "Media")) {
                ("composing", "audio") => "recording".into(),
                (s, _) => s.to_owned(),
            },
        },
        "Presence" => Event::Presence {
            jid: str_at(data, "From").to_owned(),
            online: state == "online",
        },
        "HistorySync" => Event::History(parse_history(data)),
        "QRCode" => Event::Qr {
            image: str_at(data, "qrcode").to_owned(),
            code: str_at(data, "code").to_owned(),
        },
        "PairSuccess"
        | "QRSuccess"
        | "QRTimeout"
        | "PasskeyRequest"
        | "PasskeyConfirmation"
        | "PasskeyError" => Event::Pairing,
        "Connected" => Event::Link(Link::Connected),
        "Disconnected" | "ConnectFailure" | "StreamReplaced" => Event::Link(Link::Disconnected),
        "LoggedOut" => Event::Link(Link::LoggedOut),
        "TemporaryBan" => Event::Link(Link::Banned),
        "PushName" => Event::PushName {
            jid: bare_jid(str_at(data, "JID")),
            name: str_at(data, "NewPushName").to_owned(),
        },
        "Picture" => Event::Picture {
            jid: bare_jid(str_at(data, "JID")),
        },
        _ => Event::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn audio_info_reads_duration_waveform_and_voice_flag() {
        let voice = json!({"audioMessage": {
            "PTT": true, "mimetype": "audio/ogg; codecs=opus", "seconds": 17,
            "waveform": "AAJkMg==", "directPath": "/a"}});
        assert_eq!(
            audio_info(&voice),
            Some(AudioInfo {
                seconds: 17,
                waveform: vec![0, 2, 100, 50],
                voice: true
            })
        );
        let file = json!({"ephemeralMessage": {"message": {"audioMessage": {
            "mimetype": "audio/mpeg", "seconds": "3", "waveform": "not base64"}}}});
        assert_eq!(
            audio_info(&file),
            Some(AudioInfo {
                seconds: 3,
                waveform: Vec::new(),
                voice: false
            })
        );
        assert_eq!(audio_info(&json!({"videoMessage": {"seconds": 5}})), None);
        assert_eq!(audio_info(&json!({"conversation": "hi"})), None);
    }

    fn live(message: Value) -> Value {
        json!({"event": "Message", "data": {
            "Info": {"ID": "M1", "Chat": "551@s.whatsapp.net", "Sender": "551@s.whatsapp.net",
                     "IsFromMe": false, "PushName": "Ana", "Timestamp": "2026-01-02T03:04:05Z"},
            "Message": message
        }})
    }

    fn single(event: Event) -> Change {
        match event {
            Event::Changes(mut changes) if changes.len() == 1 => changes.remove(0),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn text_and_replies() {
        let Change::New(m) = single(parse(&live(json!({"conversation": "oi"})))) else {
            panic!()
        };
        assert_eq!(
            (m.kind, m.body.as_str(), m.ts),
            (MessageKind::Text, "oi", 1767323045)
        );
        assert_eq!(m.push_name, "Ana");

        let reply = live(
            json!({"extendedTextMessage": {"text": "yes", "contextInfo": {
            "stanzaID": "Q1", "participant": "552@s.whatsapp.net",
            "quotedMessage": {"conversation": "question"}}}}),
        );
        let Change::New(m) = single(parse(&reply)) else {
            panic!()
        };
        assert_eq!(
            m.quote,
            Some(QuoteRef {
                id: "Q1".into(),
                participant: "552@s.whatsapp.net".into(),
                kind: MessageKind::Text,
                text: "question".into()
            })
        );

        // Media without a caption is quoted by kind; a document by its name.
        for (quoted, kind, text) in [
            (
                json!({"imageMessage": {"mimetype": "image/jpeg"}}),
                MessageKind::Image,
                "",
            ),
            (
                json!({"documentWithCaptionMessage": {"message": {"documentMessage":
                    {"fileName": "a.pdf"}}}}),
                MessageKind::Document,
                "a.pdf",
            ),
            (json!({"stickerMessage": {}}), MessageKind::Sticker, ""),
        ] {
            let reply = live(
                json!({"extendedTextMessage": {"text": "yes", "contextInfo": {
                "stanzaID": "Q2", "quotedMessage": quoted}}}),
            );
            let Change::New(m) = single(parse(&reply)) else {
                panic!()
            };
            let quote = m.quote.unwrap();
            assert_eq!((quote.kind, quote.text.as_str()), (kind, text));
            assert_eq!(quote_of_raw(&m.raw).unwrap(), quote);
        }
    }

    #[test]
    fn media_is_unwrapped_and_stripped() {
        let event = live(json!({"ephemeralMessage": {"message": {"imageMessage": {
            "caption": "pic", "mimetype": "image/jpeg", "mediaKey": "a2V5",
            "JPEGThumbnail": "big"}}}}));
        let Change::New(m) = single(parse(&event)) else {
            panic!()
        };
        assert_eq!(m.kind, MessageKind::Image);
        assert_eq!(m.body, "pic");
        assert_eq!(m.raw["imageMessage"]["mediaKey"], "a2V5");
        assert!(m.raw["imageMessage"].get("JPEGThumbnail").is_none());
    }

    #[test]
    fn media_with_only_a_url_can_be_downloaded() {
        let image = json!({
            "URL": "https://mmg.whatsapp.net/image",
            "mimetype": "image/jpeg",
            "mediaKey": "a2V5"
        });
        let m = new_message(json!({"imageMessage": image}));
        assert_eq!(media_message(&m.raw), Some(json!({"imageMessage": image})));
        assert_eq!(media_mime(&m.raw), "image/jpeg");

        let image = json!({
            "url": "https://mmg.whatsapp.net/image",
            "mimetype": "image/jpeg",
            "mediaKey": "a2V5"
        });
        let m = new_message(json!({"imageMessage": image}));
        assert_eq!(media_message(&m.raw), Some(json!({"imageMessage": image})));
    }

    #[test]
    fn static_media_without_a_download_url_stays_unavailable() {
        let video = json!({
            "staticURL": "https://static.whatsapp.net/downloadable?id=1",
            "mimetype": "video/mp4",
            "mediaKey": "a2V5"
        });
        let m = new_message(json!({"videoMessage": video}));
        assert_eq!(media_message(&m.raw), None);
    }

    fn new_message(message: Value) -> Message {
        match single(parse(&live(message))) {
            Change::New(m) => m,
            other => panic!("{other:?}"),
        }
    }

    fn buttons(m: &Message) -> Vec<(&str, &str)> {
        m.buttons
            .iter()
            .map(|b| (b.text.as_str(), b.url.as_str()))
            .collect()
    }

    /// What answers each button: `(format, id, position)`, or `None` for a
    /// link or a label.
    fn replies(m: &Message) -> Vec<Option<(ReplyKind, &str, u32)>> {
        m.buttons
            .iter()
            .map(|b| b.reply.as_ref().map(|r| (r.kind, r.id.as_str(), r.index)))
            .collect()
    }

    #[test]
    fn business_messages_show_their_text_media_and_buttons() {
        // WhatsApp's own announcements: the video only has a static URL.
        let flow = |name: &str, params: Value| json!({"name": name, "buttonParamsJSON": params.to_string()});
        let m = new_message(json!({"interactiveMessage": {
            "header": {"hasMediaAttachment": true, "Media": {"VideoMessage": {
                "mimetype": "video/mp4", "staticURL": "https://static.whatsapp.net/downloadable?id=1",
                "mediaKey": "a2V5"}}},
            "body": {"text": "*Pay faster* 🎁"},
            "InteractiveMessage": {"NativeFlowMessage": {"buttons": [
                flow("cta_url", json!({"display_text": "Start", "url": "https://wa.me/x"})),
                flow("cta_copy", json!({"display_text": "Copy code", "copy_code": "SAVE10"})),
                flow("quick_reply", json!({"display_text": "Not now", "id": "n"})),
                flow("cta_url", json!({"display_text": "Trap", "url": "javascript:alert(1)"})),
                flow("payment_info", json!({"currency": "BRL"}))]}}}}));
        assert_eq!(
            (m.kind, m.body.as_str()),
            (MessageKind::Video, "*Pay faster* 🎁")
        );
        assert_eq!(
            buttons(&m),
            [
                ("Start", "https://wa.me/x"),
                ("Copy code", ""),
                ("Not now", ""),
                ("Trap", "")
            ]
        );
        assert_eq!(
            replies(&m),
            [None, None, Some((ReplyKind::Interactive, "n", 0)), None]
        );
        // The code is copied, not shown in the label.
        let codes: Vec<_> = m.buttons.iter().map(|b| b.copy.as_str()).collect();
        assert_eq!(codes, ["", "SAVE10", "", ""]);
        assert_eq!(media_message(&m.raw), None);

        let image = json!({"URL": "https://mmg.whatsapp.net/x", "directPath": "/v/x",
            "mimetype": "image/jpeg", "mediaKey": "a2V5"});
        let m = new_message(json!({"templateMessage": {
            "hydratedTemplate": {
                "Title": {"ImageMessage": image},
                "hydratedContentText": "Your plan is ready",
                "hydratedFooterText": "Reply STOP to opt out",
                "hydratedButtons": [
                    {"HydratedButton": {"UrlButton": {"displayText": "Open", "URL": "https://isp.example/plan"}}, "index": 0},
                    {"HydratedButton": {"QuickReplyButton": {"displayText": "Upgrade", "ID": "u"}}, "index": 1}]},
            "templateID": "1"}}));
        assert_eq!(
            (m.kind, m.body.as_str(), m.mime.as_str()),
            (
                MessageKind::Image,
                "Your plan is ready\n\nReply STOP to opt out",
                "image/jpeg"
            )
        );
        assert_eq!(
            buttons(&m),
            [("Open", "https://isp.example/plan"), ("Upgrade", "")]
        );
        assert_eq!(replies(&m), [None, Some((ReplyKind::Template, "u", 1))]);
        assert_eq!(media_message(&m.raw), Some(json!({"imageMessage": image})));

        let m = new_message(
            json!({"templateMessage": {"Format": {"InteractiveMessageTemplate": {
            "header": {"Media": {"DocumentMessage": {"fileName": "bill.pdf", "directPath": "/d"}}},
            "body": {"text": "Your bill"}, "footer": {"text": "Thanks"}}}}}),
        );
        assert_eq!(
            (m.kind, m.body.as_str(), m.file_name.as_str()),
            (MessageKind::Document, "Your bill\n\nThanks", "bill.pdf")
        );

        let m = new_message(json!({"buttonsMessage": {"Header": {"Text": "Survey"},
            "contentText": "Did it work?", "footerText": "",
            "buttons": [{"buttonID": "y", "buttonText": {"displayText": "Yes"}, "type": 1},
                {"buttonID": "f", "buttonText": {"displayText": "Form"}, "type": 2},
                {"buttonText": {"displayText": "No id"}, "type": 1}]}}));
        assert_eq!(
            (m.kind, m.body.as_str()),
            (MessageKind::Text, "Survey\n\nDid it work?")
        );
        assert_eq!(buttons(&m), [("Yes", ""), ("Form", ""), ("No id", "")]);
        // Only a plain button with an id can be answered.
        assert_eq!(
            replies(&m),
            [Some((ReplyKind::Buttons, "y", 0)), None, None]
        );

        let m = new_message(json!({"listMessage": {"description": "Pick a day",
            "buttonText": "Days", "sections": [
                {"title": "This week", "rows": [
                    {"title": "Mon", "rowID": "1", "description": " Morning only "}]},
                {"rows": [{"title": "Tue", "rowID": "2"}]}]}}));
        assert_eq!((m.kind, m.body.as_str()), (MessageKind::Text, "Pick a day"));
        assert_eq!(buttons(&m), [("Mon", ""), ("Tue", "")]);
        let rows: Vec<_> = m
            .buttons
            .iter()
            .map(|b| (b.section.as_str(), b.description.as_str()))
            .collect();
        assert_eq!(rows, [("This week", "Morning only"), ("", "")]);
        assert_eq!(
            replies(&m),
            [
                Some((ReplyKind::List, "1", 0)),
                Some((ReplyKind::List, "2", 0))
            ]
        );
    }

    #[test]
    fn forwarded_messages_and_mentions_are_read_from_the_context() {
        let m = new_message(json!({"extendedTextMessage": {"text": "oi @5521 e @77",
            "contextInfo": {"isForwarded": true, "forwardingScore": 127,
                "mentionedJID": ["5521:4@s.whatsapp.net", "77@lid", 5]}}}));
        assert_eq!(
            context_of_raw(&m.raw),
            (
                127,
                vec!["5521@s.whatsapp.net".to_owned(), "77@lid".to_owned()]
            )
        );
        assert!(context_of_raw(&m.raw).0 >= FORWARDED_MANY);
        // Forwarded without a score counts once; a score alone does not.
        let once = json!({"ephemeralMessage": {"message": {"videoMessage": {
            "contextInfo": {"isForwarded": true}}}}});
        assert_eq!(context_of_raw(&once), (1, vec![]));
        let scored = json!({"imageMessage": {"contextInfo": {"forwardingScore": 3}}});
        assert_eq!(context_of_raw(&scored), (0, vec![]));
        assert_eq!(context_of_raw(&json!({"conversation": "oi"})), (0, vec![]));
    }

    #[test]
    fn locations_show_their_place_and_keep_their_map() {
        let m = new_message(json!({"locationMessage": {
            "degreesLatitude": -23.5505, "degreesLongitude": -46.6333,
            "name": "Praça da Sé", "address": "Sé, São Paulo", "JPEGThumbnail": "bWFw",
            "contextInfo": {"stanzaID": "Q1", "quotedMessage": {"imageMessage": {
                "JPEGThumbnail": "cGhvdG8=", "caption": "here?"}}}}}));
        assert_eq!(
            (m.kind, m.body.as_str()),
            (MessageKind::Location, "Praça da Sé")
        );
        // The map stays; the thumbnail of the photo it answers does not.
        assert!(
            m.raw["locationMessage"]["contextInfo"]["quotedMessage"]["imageMessage"]
                .get("JPEGThumbnail")
                .is_none()
        );
        assert_eq!(
            details(&m.raw),
            Some(Details::Location {
                latitude: -23.5505,
                longitude: -46.6333,
                name: "Praça da Sé".into(),
                address: "Sé, São Paulo".into(),
                caption: String::new(),
                live: false,
                thumbnail: "bWFw".into(),
            })
        );

        let m = new_message(
            json!({"ephemeralMessage": {"message": {"liveLocationMessage": {
            "degreesLatitude": 1.5, "degreesLongitude": 2.0, "caption": "on my way",
            "JPEGThumbnail": "x".repeat(MAX_MAP_THUMBNAIL + 1)}}}}),
        );
        assert_eq!(
            (m.kind, m.body.as_str()),
            (MessageKind::Location, "on my way")
        );
        assert_eq!(
            details(&m.raw),
            Some(Details::Location {
                latitude: 1.5,
                longitude: 2.0,
                name: String::new(),
                address: String::new(),
                caption: "on my way".into(),
                live: true,
                // Too large to keep.
                thumbnail: String::new(),
            })
        );

        // A place without a name has no text of its own.
        let m = new_message(
            json!({"locationMessage": {"degreesLatitude": 0.0, "degreesLongitude": 0.0}}),
        );
        assert_eq!((m.kind, m.body.as_str()), (MessageKind::Location, ""));
        assert!(details(&m.raw).is_some());
        assert_eq!(
            details(&json!({"locationMessage": {"name": "Nowhere"}})),
            None
        );
    }

    fn contacts_of(message: &Message) -> Vec<SharedContact> {
        match details(&message.raw) {
            Some(Details::Contacts { contacts }) => contacts,
            other => panic!("{other:?}"),
        }
    }

    fn phone(number: &str, jid: &str) -> ContactPhone {
        ContactPhone {
            number: number.into(),
            jid: jid.into(),
        }
    }

    #[test]
    fn contacts_are_read_from_their_vcards() {
        let card = "BEGIN:VCARD\nVERSION:3.0\nN:Silva;Ana;;;\nFN:Ana Silva\n\
            ORG:Acme\\, Inc.;Sales;\n\
            item1.TEL;waid=5511988887777:+55 11 98888-7777\nitem1.X-ABLabel:Celular\n\
            TEL;type=HOME:+55 11 3333-4444\n\
            TEL;TYPE=CELL;WAID=5511988887777:+55 11 98888-7777\nEND:VCARD";
        let m = new_message(json!({"contactMessage": {"displayName": "Ana", "vcard": card}}));
        assert_eq!((m.kind, m.body.as_str()), (MessageKind::Contact, "Ana"));
        assert_eq!(
            contacts_of(&m),
            [SharedContact {
                name: "Ana".into(),
                organization: "Acme, Inc., Sales".into(),
                phones: vec![
                    phone("+55 11 98888-7777", "5511988887777@s.whatsapp.net"),
                    phone("+55 11 3333-4444", ""),
                ],
            }]
        );

        // The card the server writes for `/send/contact`, and a card whose
        // message names nobody.
        let m = new_message(json!({"contactsArrayMessage": {"displayName": "2 contacts",
            "contacts": [
                {"displayName": "Bia", "vcard": vcard("Bia", "5521977776666")},
                {"vcard": "BEGIN:VCARD\r\nFN:Caio\r\nTEL;waid=abc:123\r\nEND:VCARD"}]}}));
        assert_eq!(m.body, "2 contacts");
        assert_eq!(
            contacts_of(&m),
            [
                SharedContact {
                    name: "Bia".into(),
                    organization: String::new(),
                    phones: vec![phone("+5521977776666", "5521977776666@s.whatsapp.net")],
                },
                SharedContact {
                    name: "Caio".into(),
                    organization: String::new(),
                    phones: vec![phone("+123", "")],
                },
            ]
        );
    }

    #[test]
    fn events_and_group_invitations_are_cards() {
        let m = new_message(json!({"eventMessage": {"name": "Churrasco",
            "description": "Traga a bebida", "startTime": 1767323045, "endTime": "1767330245",
            "location": {"name": "", "address": "Rua A, 10"},
            "joinLink": "https://call.whatsapp.com/video/x", "isCanceled": true}}));
        assert_eq!((m.kind, m.body.as_str()), (MessageKind::Event, "Churrasco"));
        assert_eq!(
            details(&m.raw),
            Some(Details::Event {
                description: "Traga a bebida".into(),
                place: "Rua A, 10".into(),
                starts: 1767323045,
                ends: 1767330245,
                canceled: true,
                call: "https://call.whatsapp.com/video/x".into(),
            })
        );
        let m = new_message(json!({"eventMessage": {"name": "Call",
            "joinLink": "javascript:alert(1)"}}));
        assert!(matches!(
            details(&m.raw),
            Some(Details::Event { call, starts: 0, .. }) if call.is_empty()
        ));

        let m = new_message(json!({"groupInviteMessage": {"groupJID": "1203@g.us",
            "groupName": "Família", "caption": "Entra aí", "inviteExpiration": 1767582245,
            "inviteCode": "abc", "JPEGThumbnail": "cGhvdG8="}}));
        assert_eq!((m.kind, m.body.as_str()), (MessageKind::Invite, "Família"));
        assert!(m.raw["groupInviteMessage"].get("JPEGThumbnail").is_none());
        assert_eq!(
            details(&m.raw),
            Some(Details::Invite {
                caption: "Entra aí".into(),
                expires: 1767582245,
            })
        );
        assert_eq!(details(&json!({"conversation": "hi"})), None);
    }

    fn poll_of(message: &Message) -> (Vec<String>, bool) {
        match details(&message.raw) {
            Some(Details::Poll {
                options,
                multiple,
                voters: 0,
            }) => (options.into_iter().map(|o| o.name).collect(), multiple),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn polls_show_their_options_and_votes_are_not_messages() {
        let options = json!([{"optionName": "Yes"}, {"optionName": "No"}, {"optionName": ""}]);
        for (message, multiple) in [
            (
                json!({"pollCreationMessage": {"name": "Lunch?", "options": options,
                    "selectableOptionsCount": 0}}),
                true,
            ),
            (
                json!({"pollCreationMessageV4": {"message": {"pollCreationMessage": {
                    "name": "Lunch?", "options": options, "selectableOptionsCount": 1}}}}),
                false,
            ),
            (
                json!({"pollCreationMessageV6": {"name": "Lunch?", "options": options}}),
                true,
            ),
        ] {
            let m = new_message(message);
            assert_eq!((m.kind, m.body.as_str()), (MessageKind::Poll, "Lunch?"));
            // Options are part of the card, not buttons.
            assert!(m.buttons.is_empty());
            assert_eq!(
                poll_of(&m),
                (vec!["Yes".to_owned(), "No".to_owned()], multiple)
            );
        }

        let vote = json!({"pollUpdateMessage": {
            "pollCreationMessageKey": {"ID": "P1", "fromMe": true, "remoteJID": "551@s.whatsapp.net"},
            "vote": {"encPayload": "eA==", "encIV": "eQ=="}}});
        assert_eq!(
            single(parse(&live(vote.clone()))),
            Change::PollUpdate {
                chat: "551@s.whatsapp.net".into(),
                poll: "P1".into()
            }
        );
        assert!(shown(&vote).skipped);
        // A vote naming no poll, and an answer to an event.
        for hidden in [
            json!({"pollUpdateMessage": {"vote": {}}}),
            json!({"encEventResponseMessage": {"encPayload": "eA=="}}),
        ] {
            assert_eq!(parse(&live(hidden.clone())), Event::Changes(vec![]));
            assert!(shown(&hidden).skipped);
        }
    }

    #[test]
    fn poll_results_name_each_voter_and_the_options_chosen() {
        assert_eq!(
            option_hash("Yes"),
            "85a39ab345d672ff8ca9b9c6876f3adcacf45ee7c1e2dbd2408fd338bd55e07e"
        );
        let results = json!({"pollMessageId": "P1", "totalVotes": 2, "votes": [
            {"voterJid": "552:7@s.whatsapp.net", "selectedOptions": ["AB", ""],
             "votedAt": "2026-01-02T03:04:05Z"},
            {"voterJid": "9@lid", "selectedOptions": [], "votedAt": "2026-01-02T03:04:06Z"},
            {"voterJid": "", "selectedOptions": ["cd"]}]});
        assert_eq!(
            poll_votes(&results),
            [
                PollVote {
                    voter: "552@s.whatsapp.net".into(),
                    options: vec!["ab".into()],
                    ts: 1767323045
                },
                PollVote {
                    voter: "9@lid".into(),
                    options: vec![],
                    ts: 1767323046
                },
            ]
        );
        assert_eq!(poll_votes(&json!({"error": "No votes found"})), []);
    }

    #[test]
    fn polls_and_answers_to_business_buttons() {
        let m = new_message(json!({"pollCreationMessageV3": {"name": "Lunch?",
            "options": [{"optionName": "Yes"}, {"optionName": "No"}], "selectableOptionsCount": 1}}));
        assert_eq!((m.kind, m.body.as_str()), (MessageKind::Poll, "Lunch?"));

        // An answer quotes the business message it answers.
        let m = new_message(json!({"buttonsResponseMessage": {
            "Response": {"SelectedDisplayText": "Yes"}, "selectedButtonID": "y",
            "contextInfo": {"stanzaID": "B1", "participant": "552@s.whatsapp.net",
                "quotedMessage": {"buttonsMessage": {"contentText": "Did it work?"}}}}}));
        assert_eq!((m.kind, m.body.as_str()), (MessageKind::Text, "Yes"));
        let quote = m.quote.unwrap();
        assert_eq!(
            (quote.id.as_str(), quote.kind, quote.text.as_str()),
            ("B1", MessageKind::Text, "Did it work?")
        );
        for (answer, text) in [
            (
                json!({"listResponseMessage": {"title": "Mon", "singleSelectReply": {}}}),
                "Mon",
            ),
            (
                json!({"templateButtonReplyMessage": {"selectedDisplayText": "Upgrade"}}),
                "Upgrade",
            ),
            (
                json!({"interactiveResponseMessage": {"body": {"text": "Sent"}}}),
                "Sent",
            ),
        ] {
            let m = new_message(answer);
            assert_eq!((m.kind, m.body.as_str()), (MessageKind::Text, text));
        }
    }

    #[test]
    fn album_items_are_messages_and_the_album_is_not() {
        let album = json!({"albumMessage": {"expectedImageCount": 2, "expectedVideoCount": 0}});
        assert_eq!(parse(&live(album.clone())), Event::Changes(vec![]));

        let photo = json!({"caption": "beach", "mimetype": "image/jpeg", "directPath": "/p"});
        let m = new_message(
            json!({"associatedChildMessage": {"message": {"imageMessage": photo}},
            "messageContextInfo": {}}),
        );
        assert_eq!((m.kind, m.body.as_str()), (MessageKind::Image, "beach"));
        assert_eq!(media_message(&m.raw), Some(json!({"imageMessage": photo})));

        // A reply to an album quotes it as the media it holds.
        let m = new_message(
            json!({"extendedTextMessage": {"text": "nice", "contextInfo": {
            "stanzaID": "A1", "quotedMessage": album}}}),
        );
        let quote = m.quote.unwrap();
        assert_eq!((quote.kind, quote.text.as_str()), (MessageKind::Image, ""));

        // Round video notes download as videos.
        let note = json!({"mimetype": "video/mp4", "directPath": "/v", "seconds": 5});
        let m = new_message(json!({"ptvMessage": note}));
        assert_eq!(m.kind, MessageKind::Video);
        assert_eq!(media_message(&m.raw), Some(json!({"videoMessage": note})));
    }

    #[test]
    fn reactions_edits_and_revokes() {
        let reaction = live(json!({"reactionMessage": {"key": {"ID": "T1"}, "text": "👍"}}));
        assert!(matches!(
            single(parse(&reaction)),
            Change::Reaction { ref target, ref emoji, .. } if target == "T1" && emoji == "👍"
        ));
        let edit = live(json!({"protocolMessage": {"type": 14, "key": {"ID": "T1"},
            "editedMessage": {"conversation": "fixed"}}}));
        assert_eq!(
            single(parse(&edit)),
            Change::Edit {
                chat: "551@s.whatsapp.net".into(),
                target: "T1".into(),
                body: "fixed".into()
            }
        );
        let revoke = live(json!({"protocolMessage": {"type": 0, "key": {"ID": "T1"}}}));
        assert!(matches!(single(parse(&revoke)), Change::Revoke { .. }));
        let notice = live(json!({"protocolMessage": {"type": 5}}));
        assert_eq!(parse(&notice), Event::Changes(vec![]));
        let key_share = live(
            json!({"senderKeyDistributionMessage": {"groupID": "1@g.us"},
            "messageContextInfo": {"messageSecret": "x"}}),
        );
        assert_eq!(parse(&key_share), Event::Changes(vec![]));
    }

    #[test]
    fn receipts_use_the_top_level_state() {
        let event = json!({"event": "Receipt", "state": "Read", "data": {
            "Chat": "551@s.whatsapp.net", "MessageIDs": ["A", "B"], "Type": "read"}});
        assert_eq!(
            parse(&event),
            Event::Receipt(Receipt {
                chat: "551@s.whatsapp.net".into(),
                ids: vec!["A".into(), "B".into()],
                read_self: false,
                status: Status::Read
            })
        );
        let unknown = json!({"event": "Receipt", "data": {"Type": "retry"}});
        assert_eq!(parse(&unknown), Event::Other);
    }

    #[test]
    fn history_sync_conversations() {
        let event = json!({"event": "HistorySync", "data": {"Data": {
            "syncType": 2, "progress": 40,
            "pushnames": [{"ID": "552@s.whatsapp.net", "pushname": "Bia"}],
            "conversations": [{
                "ID": "120@g.us", "name": "Group", "unreadCount": 2, "conversationTimestamp": 1700000000,
                "messages": [{"message": {
                    "key": {"remoteJID": "120@g.us", "fromMe": false, "ID": "H1", "participant": "552@s.whatsapp.net"},
                    "message": {"conversation": "old"}, "messageTimestamp": 1700000000, "status": 4}}]
            }, {"ID": "status@broadcast", "messages": []},
            {"ID": "1792318046@broadcast", "messages": []}]
        }}});
        let Event::History(history) = parse(&event) else {
            panic!()
        };
        assert_eq!(history.progress, Some(40));
        assert_eq!(history.chats.len(), 1);
        let chat = &history.chats[0];
        assert_eq!((chat.name.as_str(), chat.unread), ("Group", 2));
        let Change::New(m) = &chat.messages[0] else {
            panic!()
        };
        assert_eq!(
            (m.sender.as_str(), m.status),
            ("552@s.whatsapp.net", Status::Read)
        );
        assert_eq!(
            history.push_names,
            vec![("552@s.whatsapp.net".into(), "Bia".into())]
        );
    }

    #[test]
    fn history_sync_maps_lids_to_phone_numbers() {
        let event = json!({"event": "HistorySync", "data": {"Data": {
            "syncType": 6,
            "phoneNumberToLidMappings": [
                {"lidJID": "77@lid", "pnJID": "5511999990000@s.whatsapp.net"},
                {"lidJID": "", "pnJID": "5511999990001@s.whatsapp.net"},
                {"lidJID": "88@lid", "pnJID": "5511999990004@s.whatsapp.net"}],
            "conversations": [
                {"ID": "88@lid", "pnJID": "5511999990002@s.whatsapp.net", "messages": []},
                {"ID": "5511999990003@s.whatsapp.net", "lidJID": "99@lid", "messages": []},
                {"ID": "120@g.us", "messages": []}]
        }}});
        let Event::History(history) = parse(&event) else {
            panic!()
        };
        assert!(history.on_demand);
        assert_eq!(
            history.lid_map,
            vec![
                ("77@lid".into(), "5511999990000@s.whatsapp.net".into()),
                ("88@lid".into(), "5511999990004@s.whatsapp.net".into()),
                ("99@lid".into(), "5511999990003@s.whatsapp.net".into()),
            ]
        );
    }

    fn aliases_of(event: &str, info: Value) -> Vec<(String, String)> {
        let Event::Changes(changes) = parse(&json!({"event": event, "data": {
            "Info": info, "Message": {"conversation": "oi"}}}))
        else {
            panic!()
        };
        assert!(matches!(changes.last(), Some(Change::New(_))));
        changes
            .into_iter()
            .filter_map(|c| match c {
                Change::Alias { lid, pn } => Some((lid, pn)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn live_messages_reveal_lid_aliases() {
        let pair = |lid: &str, pn: &str| (lid.to_owned(), pn.to_owned());
        // Incoming, the server already moved the chat to the phone JID.
        let incoming = json!({"ID": "M1", "Chat": "551@s.whatsapp.net",
            "Sender": "551@s.whatsapp.net", "SenderAlt": "77@lid", "IsFromMe": false});
        assert_eq!(
            aliases_of("Message", incoming),
            [pair("77@lid", "551@s.whatsapp.net")]
        );
        // Sent from the phone to a LID chat: our own devices and the recipient.
        let own = json!({"ID": "M2", "Chat": "77@lid", "Sender": "5521:12@s.whatsapp.net",
            "SenderAlt": "11:12@lid", "RecipientAlt": "551@s.whatsapp.net", "IsFromMe": true});
        assert_eq!(
            aliases_of("Message", own),
            [
                pair("11@lid", "5521@s.whatsapp.net"),
                pair("77@lid", "551@s.whatsapp.net")
            ]
        );
        // A group participant; the group itself has no alias.
        let group = json!({"ID": "M3", "Chat": "1@g.us", "Sender": "88@lid",
            "SenderAlt": "552@s.whatsapp.net", "IsFromMe": false, "IsGroup": true});
        assert_eq!(
            aliases_of("Message", group),
            [pair("88@lid", "552@s.whatsapp.net")]
        );
        // The server's echo of a send names neither alternative.
        let echo = json!({"ID": "M4", "Chat": "77@lid",
            "Sender": "5521:83@s.whatsapp.net", "IsFromMe": true});
        assert!(aliases_of("SendMessage", echo).is_empty());
    }

    #[test]
    fn broadcast_list_messages_join_the_chat_with_their_sender() {
        let from_list = |info: Value| {
            parse(&json!({"event": "Message", "data": {
                "Info": info, "Message": {"conversation": "bom dia"}}}))
        };
        let Event::Changes(changes) = from_list(json!({"ID": "M1",
            "Chat": "1792318046@broadcast", "Sender": "551:3@s.whatsapp.net",
            "SenderAlt": "77@lid", "IsFromMe": false, "IsGroup": true}))
        else {
            panic!()
        };
        assert_eq!(
            changes[0],
            Change::Alias {
                lid: "77@lid".into(),
                pn: "551@s.whatsapp.net".into()
            }
        );
        let Some(Change::New(m)) = changes.last() else {
            panic!()
        };
        assert_eq!(
            (m.chat.as_str(), m.sender.as_str(), m.body.as_str()),
            ("551@s.whatsapp.net", "551@s.whatsapp.net", "bom dia")
        );
        // Our own send to a list, a status and a list without a sender.
        for info in [
            json!({"ID": "M2", "Chat": "1792318046@broadcast",
                "Sender": "5521:12@s.whatsapp.net", "IsFromMe": true}),
            json!({"ID": "M3", "Chat": "status@broadcast",
                "Sender": "551@s.whatsapp.net", "IsFromMe": false}),
            json!({"ID": "M4", "Chat": "1792318046@broadcast", "IsFromMe": false}),
        ] {
            assert_eq!(from_list(info), Event::Changes(Vec::new()));
        }
    }

    #[test]
    fn device_jids_are_kept_bare() {
        let Event::Changes(changes) = parse(&json!({"event": "Message", "data": {
            "Info": {"ID": "M1", "Chat": "1@g.us", "Sender": "11:12@lid", "IsFromMe": false},
            "Message": {"conversation": "oi"}}}))
        else {
            panic!()
        };
        let Some(Change::New(m)) = changes.last() else {
            panic!()
        };
        assert_eq!((m.chat.as_str(), m.sender.as_str()), ("1@g.us", "11@lid"));
        assert_eq!(
            parse(&json!({"event": "PushName", "data": {
                "JID": "5521.0:3@s.whatsapp.net", "NewPushName": "Ana"}})),
            Event::PushName {
                jid: "5521@s.whatsapp.net".into(),
                name: "Ana".into()
            }
        );
    }

    #[test]
    fn connection_and_unknown_events() {
        assert_eq!(
            parse(&json!({"event": "LoggedOut", "data": {}})),
            Event::Link(Link::LoggedOut)
        );
        assert_eq!(
            parse(&json!({"event": "CallOffer", "data": {}})),
            Event::Other
        );
        assert!(matches!(
            parse(
                &json!({"event": "QRCode", "data": {"qrcode": "data:image/png;base64,x", "code": "c"}})
            ),
            Event::Qr { .. }
        ));
    }
}
