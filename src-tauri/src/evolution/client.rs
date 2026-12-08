//! REST adapter for an Evolution Go server (`pkg/routes/routes.go`).
//!
//! Admin routes take the server's global key and instance routes the
//! instance token; the two are distinct types so a call cannot pick the wrong
//! scope. Non-2xx responses are mapped before `{message, data}` is unwrapped,
//! and server messages are sanitized because some echo request data.

use std::time::Duration;

use crate::i18n::tr;
use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;
use url::Url;

use super::model::{PollVote, poll_votes};
use crate::secrets::Secret;

const TIMEOUT: Duration = Duration::from_secs(20);
/// Uploads and media downloads carry whole files.
const MEDIA_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_ERROR_CHARS: usize = 200;

/// Events this client consumes. `POST /instance/connect` replaces the list, so
/// any category the instance already had is kept as well (see `connect`).
pub const SUBSCRIPTIONS: &[&str] = &[
    "MESSAGE",
    "SEND_MESSAGE",
    "READ_RECEIPT",
    "CONNECTION",
    "QRCODE",
    "PRESENCE",
    "HISTORY_SYNC",
    "CHAT_PRESENCE",
    "CONTACT",
    "GROUP",
    "PICTURE",
];

/// The server's `GLOBAL_API_KEY`.
#[derive(Clone)]
pub struct AdminKey(pub Secret);

/// One instance's token; it also selects the instance on the server.
#[derive(Clone)]
pub struct InstanceToken(pub Secret);

impl InstanceToken {
    /// A new random token for `POST /instance/create`.
    pub fn generate() -> Self {
        let bytes: [u8; 32] = rand::random();
        Self(Secret::new(hex::encode(bytes)))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EvoError {
    #[error("the server refused the credentials")]
    Unauthorized,
    #[error("the server address or route was not found")]
    NotFound,
    #[error("{}", crate::i18n::tr_args("the server returned {status}: {message}", &[("status", status.to_string()), ("message", message.clone())]))]
    Http { status: u16, message: String },
    #[error("the server did not answer in time")]
    Timeout,
    /// A send whose outcome is unknown (timeout or connection loss after the
    /// request left); it must not be retried blindly.
    #[error("the message may or may not have been sent")]
    Ambiguous,
    #[error("{}", crate::i18n::tr_args("could not reach the server: {error}", &[("error", .0.clone())]))]
    Network(String),
    #[error("{}", crate::i18n::tr_args("unexpected server response: {error}", &[("error", .0.clone())]))]
    Invalid(String),
    #[error("{}", crate::i18n::tr_args("invalid server address: {error}", &[("error", .0.clone())]))]
    BadUrl(String),
    /// WhatsApp's CDN no longer has the file; only the phone can resend it.
    #[error("this media is no longer on WhatsApp's servers; open it on your phone")]
    MediaGone,
}

pub type EvoResult<T> = Result<T, EvoError>;

/// Accept `https://host[:port][/prefix]`; plain HTTP only for loopback.
pub fn parse_base_url(input: &str) -> EvoResult<Url> {
    let trimmed = input.trim().trim_end_matches('/');
    let url = Url::parse(trimmed).map_err(|e| EvoError::BadUrl(e.to_string()))?;
    let loopback = matches!(
        url.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]" | "::1")
    );
    match url.scheme() {
        "https" => {}
        "http" if loopback => {}
        _ => return Err(EvoError::BadUrl(tr("use an https:// address"))),
    }
    if url.host_str().is_none_or(str::is_empty)
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(EvoError::BadUrl(tr("use only scheme, host and path")));
    }
    Ok(url)
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct InstanceSummary {
    pub id: String,
    pub name: String,
    pub connected: bool,
    /// Paired account JID, empty before pairing.
    pub jid: String,
}

/// An instance row including what `connect` must preserve. Never logged.
#[derive(Clone, Deserialize)]
pub struct InstanceRow {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    token: String,
    #[serde(default)]
    pub connected: bool,
    #[serde(default)]
    pub jid: String,
    #[serde(default)]
    pub webhook: String,
    #[serde(default, rename = "rabbitmqEnable")]
    pub rabbitmq_enable: String,
    #[serde(default, rename = "natsEnable")]
    pub nats_enable: String,
    #[serde(default, rename = "websocketEnable")]
    pub websocket_enable: String,
    #[serde(default)]
    pub events: String,
}

impl std::fmt::Debug for InstanceRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InstanceRow")
            .field("id", &self.id)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl InstanceRow {
    pub fn summary(&self) -> InstanceSummary {
        InstanceSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            connected: self.connected,
            jid: self.jid.clone(),
        }
    }

    /// Whether `connect` must run: the client is down, the WebSocket is off
    /// or a category this app needs is not subscribed.
    pub fn needs_connect(&self) -> bool {
        let subscribed: Vec<&str> = self.events.split(',').map(str::trim).collect();
        !self.connected
            || !matches!(self.websocket_enable.as_str(), "true" | "enabled")
            || !(subscribed.contains(&"ALL")
                || SUBSCRIPTIONS.iter().all(|s| subscribed.contains(s)))
    }

    pub fn token(&self) -> Option<InstanceToken> {
        (!self.token.is_empty()).then(|| InstanceToken(Secret::new(self.token.clone())))
    }
}

/// The `POST /instance/connect` body: WebSocket on, our subscriptions plus
/// the instance's own, and its webhook/RabbitMQ/NATS settings untouched.
pub fn connect_payload(existing: Option<&InstanceRow>) -> Value {
    let mut subscribe: Vec<String> = SUBSCRIPTIONS.iter().map(|s| s.to_string()).collect();
    // Older servers store "enabled"; anything else unset is off.
    let enabled = |v: &str| {
        if v == "true" || v == "enabled" {
            v.to_owned()
        } else {
            "false".to_owned()
        }
    };
    let (webhook, rabbitmq, nats) = match existing {
        Some(row) => {
            for event in row.events.split(',').map(str::trim) {
                if !event.is_empty() && !subscribe.iter().any(|s| s == event) {
                    subscribe.push(event.to_owned());
                }
            }
            (
                row.webhook.clone(),
                enabled(&row.rabbitmq_enable),
                enabled(&row.nats_enable),
            )
        }
        None => (String::new(), "false".into(), "false".into()),
    };
    json!({
        "subscribe": subscribe,
        "webhookUrl": webhook,
        "websocketEnable": "true",
        "rabbitmqEnable": rabbitmq,
        "natsEnable": nats,
    })
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct ConnectionStatus {
    pub connected: bool,
    pub logged_in: bool,
    pub name: String,
}

/// `GET /instance/qr`; the QR data and passkey fields are credentials.
#[derive(Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct QrCode {
    /// Image representation (a data URL when prefixed).
    #[serde(default)]
    pub qrcode: String,
    #[serde(default)]
    pub code: String,
    #[serde(default, rename(deserialize = "passkeyStage"))]
    pub passkey_stage: String,
    #[serde(default, rename(deserialize = "passkeyOpenUrl"))]
    pub passkey_open_url: String,
    #[serde(default, rename(deserialize = "passkeyCode"))]
    pub passkey_code: String,
}

impl std::fmt::Debug for QrCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("QrCode(<redacted>)")
    }
}

/// `quoted` of the `/send` routes.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Quote {
    #[serde(rename = "messageId")]
    pub message_id: String,
    pub participant: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum MediaKind {
    Image,
    Video,
    Audio,
    Document,
}

impl MediaKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Document => "document",
        }
    }
}

/// `POST /message/buttonreply`: the answer to a quick reply button or list
/// row of the message `id`.
pub struct ButtonAnswer<'a> {
    pub id: &'a str,
    /// Sender of the answered message; required in groups.
    pub participant: &'a str,
    /// Format of the answered message: `buttons`, `template`, `interactive`
    /// or `list`.
    pub kind: &'a str,
    pub button_id: &'a str,
    pub text: &'a str,
    /// Position of a template button.
    pub index: u32,
    /// Text of the answered message, quoted with the answer.
    pub quoted: &'a str,
}

pub struct MediaUpload {
    pub kind: MediaKind,
    pub bytes: Vec<u8>,
    pub filename: String,
    pub mime: String,
    pub caption: String,
}

/// A page of the server's private journal (`GET /chat/events`).
#[derive(Debug, Clone, Deserialize)]
pub struct EventPage {
    #[serde(default)]
    pub events: Vec<JournalEntry>,
    #[serde(default, rename = "nextCursor")]
    pub next_cursor: String,
    #[serde(default, rename = "hasMore")]
    pub has_more: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct JournalEntry {
    pub id: String,
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Contact {
    pub jid: String,
    pub name: String,
}

pub struct ArchivedChat {
    pub jid: String,
    pub phone_jid: Option<String>,
}

pub struct Client {
    http: reqwest::Client,
    base: Url,
    timeout: Duration,
}

fn key_header(secret: &Secret) -> (&'static str, &str) {
    ("apikey", secret.expose())
}

fn sanitize_message(raw: &str) -> String {
    let text = crate::reporting::sanitize::text(raw);
    text.chars().take(MAX_ERROR_CHARS).collect()
}

fn map_send_error(err: reqwest::Error) -> EvoError {
    // Once the request may have reached the server the outcome is unknown.
    if err.is_connect() {
        EvoError::Network(sanitize_message(&err.without_url().to_string()))
    } else {
        EvoError::Ambiguous
    }
}

/// The server reports an expired CDN download as a 500 naming the CDN status.
fn media_error(err: EvoError) -> EvoError {
    match err {
        EvoError::Http {
            status: 500,
            message,
        } if ["403", "404", "410"]
            .iter()
            .any(|code| message.contains(&format!("status code {code}"))) =>
        {
            EvoError::MediaGone
        }
        other => other,
    }
}

fn map_error(err: reqwest::Error) -> EvoError {
    if err.is_timeout() {
        EvoError::Timeout
    } else {
        // reqwest errors name the URL; ours has no secrets, but keep it short.
        EvoError::Network(sanitize_message(&err.without_url().to_string()))
    }
}

impl Client {
    pub fn new(base: Url) -> EvoResult<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("FastZap/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| EvoError::Network(e.to_string()))?;
        Ok(Self {
            http,
            base,
            timeout: TIMEOUT,
        })
    }

    pub fn base(&self) -> &Url {
        &self.base
    }

    fn url(&self, path: &str) -> Url {
        let mut url = self.base.clone();
        let joined = format!("{}{}", url.path().trim_end_matches('/'), path);
        url.set_path(&joined);
        url
    }

    /// Check the status, then unwrap `data`.
    async fn finish(response: reqwest::Response) -> EvoResult<Value> {
        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        match status {
            s if s.is_success() => Ok(body.get("data").cloned().unwrap_or(Value::Null)),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(EvoError::Unauthorized),
            StatusCode::NOT_FOUND => Err(EvoError::NotFound),
            s => Err(EvoError::Http {
                status: s.as_u16(),
                message: sanitize_message(
                    body.get("error")
                        .or_else(|| body.get("message"))
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                ),
            }),
        }
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        key: &Secret,
        body: Option<&Value>,
    ) -> EvoResult<Value> {
        self.call_url(method, self.url(path), key, body).await
    }

    async fn call_url(
        &self,
        method: Method,
        url: Url,
        key: &Secret,
        body: Option<&Value>,
    ) -> EvoResult<Value> {
        let (name, value) = key_header(key);
        let mut request = self
            .http
            .request(method, url)
            .header(name, value)
            .timeout(self.timeout);
        if let Some(body) = body {
            request = request.json(body);
        }
        Self::finish(request.send().await.map_err(map_error)?).await
    }

    /// A message-creating call: a timeout after sending is `Ambiguous`.
    async fn send_call(&self, path: &str, key: &Secret, body: &Value) -> EvoResult<Value> {
        let (name, value) = key_header(key);
        let response = self
            .http
            .post(self.url(path))
            .header(name, value)
            .timeout(self.timeout)
            .json(body)
            .send()
            .await
            .map_err(map_send_error)?;
        Self::finish_send(response).await
    }

    /// The answer to a message-creating call. A reverse proxy that gave up
    /// waiting says nothing about the send: the server may still do it.
    async fn finish_send(response: reqwest::Response) -> EvoResult<Value> {
        if matches!(
            response.status(),
            StatusCode::BAD_GATEWAY | StatusCode::GATEWAY_TIMEOUT
        ) {
            return Err(EvoError::Ambiguous);
        }
        Self::finish(response).await
    }

    pub async fn server_ok(&self) -> EvoResult<()> {
        let response = self
            .http
            .get(self.url("/server/ok"))
            .timeout(self.timeout)
            .send()
            .await
            .map_err(map_error)?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(EvoError::Http {
                status: response.status().as_u16(),
                message: String::new(),
            })
        }
    }

    // ---- Admin scope ----

    pub async fn instances(&self, admin: &AdminKey) -> EvoResult<Vec<InstanceRow>> {
        let data = self
            .call(Method::GET, "/instance/all", &admin.0, None)
            .await?;
        serde_json::from_value(data).map_err(|e| EvoError::Invalid(e.to_string()))
    }

    pub async fn instance(&self, admin: &AdminKey, id: &str) -> EvoResult<InstanceRow> {
        self.instances(admin)
            .await?
            .into_iter()
            .find(|row| row.id == id)
            .ok_or(EvoError::NotFound)
    }

    /// Create an instance; returns its id.
    pub async fn create_instance(
        &self,
        admin: &AdminKey,
        name: &str,
        token: &InstanceToken,
    ) -> EvoResult<String> {
        let body = json!({"name": name, "token": token.0.expose()});
        let data = self
            .call(Method::POST, "/instance/create", &admin.0, Some(&body))
            .await?;
        data.get("id")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| EvoError::Invalid(tr("missing instance id")))
    }

    /// Start the instance's WhatsApp client again from its stored device.
    /// This is the only call that revives a client the server keeps without
    /// a socket (`POST /instance/reconnect` refuses a disconnected client).
    /// The server requires `number`, the paired phone; it only uses it to
    /// look the device up when the instance has no JID.
    pub async fn force_reconnect(&self, admin: &AdminKey, id: &str, number: &str) -> EvoResult<()> {
        let mut url = self.url("/instance/forcereconnect");
        url.path_segments_mut()
            .map_err(|()| EvoError::Invalid(tr("server address cannot take a path")))?
            .push(id);
        let body = json!({ "number": number });
        self.call_url(Method::POST, url, &admin.0, Some(&body))
            .await
            .map(drop)
    }

    // ---- Instance scope ----

    pub async fn connect(&self, token: &InstanceToken, payload: &Value) -> EvoResult<()> {
        self.call(Method::POST, "/instance/connect", &token.0, Some(payload))
            .await
            .map(drop)
    }

    pub async fn status(&self, token: &InstanceToken) -> EvoResult<ConnectionStatus> {
        let data = self
            .call(Method::GET, "/instance/status", &token.0, None)
            .await?;
        let flag = |k: &str| data.get(k).and_then(Value::as_bool).unwrap_or(false);
        Ok(ConnectionStatus {
            connected: flag("Connected"),
            logged_in: flag("LoggedIn"),
            name: data
                .get("Name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        })
    }

    /// Starts pairing on the server; call only while the account needs it.
    pub async fn qr(&self, token: &InstanceToken) -> EvoResult<QrCode> {
        let data = self
            .call(Method::GET, "/instance/qr", &token.0, None)
            .await?;
        serde_json::from_value(data).map_err(|e| EvoError::Invalid(e.to_string()))
    }

    pub async fn pair_phone(&self, token: &InstanceToken, phone: &str) -> EvoResult<String> {
        let body = json!({"phone": phone, "subscribe": SUBSCRIPTIONS});
        let data = self
            .call(Method::POST, "/instance/pair", &token.0, Some(&body))
            .await?;
        data.get("PairingCode")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| EvoError::Invalid(tr("missing pairing code")))
    }

    pub async fn logout(&self, token: &InstanceToken) -> EvoResult<()> {
        self.call(Method::DELETE, "/instance/logout", &token.0, None)
            .await
            .map(drop)
    }

    /// Send text; returns the WhatsApp message id (`data.Info.ID`).
    pub async fn send_text(
        &self,
        token: &InstanceToken,
        number: &str,
        text: &str,
        id: &str,
        quote: Option<&Quote>,
    ) -> EvoResult<String> {
        let mut body = Self::send_body(number, id, quote);
        body["text"] = text.into();
        let data = self.send_call("/send/text", &token.0, &body).await?;
        sent_id(&data, id)
    }

    pub async fn send_media(
        &self,
        token: &InstanceToken,
        number: &str,
        media: MediaUpload,
        id: &str,
        quote: Option<&Quote>,
    ) -> EvoResult<String> {
        let part = reqwest::multipart::Part::bytes(media.bytes)
            .file_name(media.filename.clone())
            .mime_str(&media.mime)
            .map_err(|e| EvoError::Invalid(e.to_string()))?;
        let mut form = reqwest::multipart::Form::new()
            .text("number", number.to_owned())
            .text("type", media.kind.as_str())
            .text("id", id.to_owned())
            .text("filename", media.filename)
            .part("file", part);
        if number.contains('@') {
            form = form.text("formatJid", "false");
        }
        if !media.caption.is_empty() {
            form = form.text("caption", media.caption);
        }
        if let Some(quote) = quote {
            form = form
                .text("quoted.messageId", quote.message_id.clone())
                .text("quoted.participant", quote.participant.clone());
        }
        let (name, value) = key_header(&token.0);
        let response = self
            .http
            .post(self.url("/send/media"))
            .header(name, value)
            .timeout(MEDIA_TIMEOUT)
            .multipart(form)
            .send()
            .await
            .map_err(map_send_error)?;
        let data = Self::finish_send(response).await?;
        sent_id(&data, id)
    }

    /// The body of a `/send` route: recipient, message id and reply target.
    fn send_body(number: &str, id: &str, quote: Option<&Quote>) -> Value {
        let mut body = json!({"number": number, "id": id});
        // A known JID must not be reformatted (Brazilian ninth digit, LIDs).
        if number.contains('@') {
            body["formatJid"] = false.into();
        }
        if let Some(quote) = quote {
            body["quoted"] = serde_json::to_value(quote).unwrap_or_default();
        }
        body
    }

    /// Share a contact by name and phone number (digits with country code);
    /// the server writes its vCard.
    pub async fn send_contact(
        &self,
        token: &InstanceToken,
        number: &str,
        name: &str,
        phone: &str,
        id: &str,
        quote: Option<&Quote>,
    ) -> EvoResult<String> {
        let mut body = Self::send_body(number, id, quote);
        body["vcard"] = json!({"fullName": name, "organization": "", "phone": phone});
        let data = self.send_call("/send/contact", &token.0, &body).await?;
        sent_id(&data, id)
    }

    /// Create a poll where one option, or any number of them (`multiple`),
    /// may be chosen.
    pub async fn send_poll(
        &self,
        token: &InstanceToken,
        number: &str,
        question: &str,
        options: &[String],
        multiple: bool,
        id: &str,
    ) -> EvoResult<String> {
        let mut body = Self::send_body(number, id, None);
        body["question"] = question.into();
        body["options"] = json!(options);
        // 0 lets a voter choose any number of options.
        body["maxAnswer"] = u8::from(!multiple).into();
        let data = self.send_call("/send/poll", &token.0, &body).await?;
        sent_id(&data, id)
    }

    /// Vote in a poll with the names of the options chosen; none withdraws
    /// the vote. `participant` is the poll's author, required in groups for
    /// polls of others. Returns when WhatsApp took the vote (Unix seconds).
    pub async fn poll_vote(
        &self,
        token: &InstanceToken,
        chat: &str,
        poll: &str,
        from_me: bool,
        participant: &str,
        options: &[String],
    ) -> EvoResult<i64> {
        let mut body = json!({
            "number": chat, "pollId": poll, "fromMe": from_me, "options": options,
        });
        if !participant.is_empty() {
            body["participant"] = participant.into();
        }
        let data = self.send_call("/message/pollvote", &token.0, &body).await?;
        Ok(data
            .pointer("/Info/Timestamp")
            .and_then(Value::as_str)
            .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
            .map_or_else(|| chrono::Utc::now().timestamp(), |at| at.timestamp()))
    }

    /// The votes the server saw for a poll. `NotFound` when it saw none, or
    /// when the server predates the route.
    pub async fn poll_votes(&self, token: &InstanceToken, poll: &str) -> EvoResult<Vec<PollVote>> {
        let mut url = self.url("/polls");
        url.path_segments_mut()
            .map_err(|()| EvoError::Invalid(tr("server address cannot take a path")))?
            .push(poll)
            .push("results");
        let (name, value) = key_header(&token.0);
        let response = self
            .http
            .get(url)
            .header(name, value)
            .timeout(self.timeout)
            .send()
            .await
            .map_err(map_error)?;
        // This route answers with the results themselves, not in `data`.
        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        match status {
            s if s.is_success() => Ok(poll_votes(&body)),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(EvoError::Unauthorized),
            StatusCode::NOT_FOUND => Err(EvoError::NotFound),
            s => Err(EvoError::Http {
                status: s.as_u16(),
                message: sanitize_message(str_field(&body, "error")),
            }),
        }
    }

    /// Answer a quick reply button or list row as the phone does when it is
    /// tapped; returns the WhatsApp id of the answer.
    pub async fn button_reply(
        &self,
        token: &InstanceToken,
        chat: &str,
        answer: &ButtonAnswer<'_>,
    ) -> EvoResult<String> {
        let mut body = json!({
            "number": chat,
            "id": answer.id,
            "type": answer.kind,
            "buttonId": answer.button_id,
            "displayText": answer.text,
            "index": answer.index,
            "quotedText": answer.quoted,
        });
        if !answer.participant.is_empty() {
            body["participant"] = answer.participant.into();
        }
        let data = self
            .send_call("/message/buttonreply", &token.0, &body)
            .await?;
        data.pointer("/Info/ID")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| EvoError::Invalid(tr("missing message id")))
    }

    pub async fn react(
        &self,
        token: &InstanceToken,
        chat: &str,
        message_id: &str,
        from_me: bool,
        participant: &str,
        reaction: &str,
    ) -> EvoResult<()> {
        let mut body = json!({
            "number": chat, "id": message_id, "fromMe": from_me, "reaction": reaction,
        });
        if !participant.is_empty() {
            body["participant"] = participant.into();
        }
        self.send_call("/message/react", &token.0, &body)
            .await
            .map(drop)
    }

    pub async fn mark_read(
        &self,
        token: &InstanceToken,
        chat: &str,
        ids: &[String],
    ) -> EvoResult<()> {
        let body = json!({"number": chat, "id": ids});
        self.call(Method::POST, "/message/markread", &token.0, Some(&body))
            .await
            .map(drop)
    }

    /// `composing` or `paused`; no `delay`, which would keep a server loop alive.
    pub async fn presence(&self, token: &InstanceToken, chat: &str, state: &str) -> EvoResult<()> {
        let body = json!({"number": chat, "state": state, "isAudio": false});
        self.call(Method::POST, "/message/presence", &token.0, Some(&body))
            .await
            .map(drop)
    }

    pub async fn edit(
        &self,
        token: &InstanceToken,
        chat: &str,
        message_id: &str,
        text: &str,
    ) -> EvoResult<()> {
        let body = json!({"chat": chat, "messageId": message_id, "message": text});
        self.send_call("/message/edit", &token.0, &body)
            .await
            .map(drop)
    }

    pub async fn delete(
        &self,
        token: &InstanceToken,
        chat: &str,
        message_id: &str,
    ) -> EvoResult<()> {
        let body = json!({"chat": chat, "messageId": message_id});
        self.send_call("/message/delete", &token.0, &body)
            .await
            .map(drop)
    }

    /// Decrypt a media message; returns a data URL.
    pub async fn download_media(
        &self,
        token: &InstanceToken,
        message: &Value,
    ) -> EvoResult<String> {
        let (name, value) = key_header(&token.0);
        let response = self
            .http
            .post(self.url("/message/downloadmedia"))
            .header(name, value)
            .timeout(MEDIA_TIMEOUT)
            .json(&json!({"message": message}))
            .send()
            .await
            .map_err(map_error)?;
        let data = Self::finish(response).await.map_err(media_error)?;
        data.get("base64")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| EvoError::Invalid(tr("missing media")))
    }

    /// Profile picture URL; `None` when the contact has none.
    pub async fn avatar(&self, token: &InstanceToken, jid: &str) -> EvoResult<Option<String>> {
        let body = json!({"number": jid, "preview": true});
        match self
            .call(Method::POST, "/user/avatar", &token.0, Some(&body))
            .await
        {
            Ok(data) => Ok(data
                .get("url")
                .or_else(|| data.get("URL"))
                .and_then(Value::as_str)
                .filter(|u| u.starts_with("https://"))
                .map(str::to_owned)),
            Err(EvoError::Http { .. } | EvoError::NotFound) => Ok(None),
            Err(other) => Err(other),
        }
    }

    pub async fn contacts(&self, token: &InstanceToken) -> EvoResult<Vec<Contact>> {
        let data = self
            .call(Method::GET, "/user/contacts", &token.0, None)
            .await?;
        let rows = data.as_array().cloned().unwrap_or_default();
        Ok(rows
            .iter()
            .filter_map(|row| {
                let text = |k: &str| row.get(k).and_then(Value::as_str).unwrap_or("").trim();
                let jid = text("Jid");
                let name = [
                    text("FullName"),
                    text("FirstName"),
                    text("BusinessName"),
                    text("PushName"),
                ]
                .into_iter()
                .find(|n| !n.is_empty())?;
                (!jid.is_empty()).then(|| Contact {
                    jid: jid.to_owned(),
                    name: name.to_owned(),
                })
            })
            .collect())
    }

    /// Archived chats from the server's copy of the phone's app state
    /// (read-only), each with its phone JID when the chat is a LID.
    pub async fn archived_chats(&self, token: &InstanceToken) -> EvoResult<Vec<ArchivedChat>> {
        let data = self
            .call(Method::GET, "/chat/settings", &token.0, None)
            .await?;
        let rows = data.as_array().cloned().unwrap_or_default();
        Ok(rows
            .iter()
            .filter(|row| row.get("archived").and_then(Value::as_bool) == Some(true))
            .filter_map(|row| {
                let text = |k: &str| row.get(k).and_then(Value::as_str).unwrap_or("").trim();
                let phone = text("phoneJid");
                (!text("chat").is_empty()).then(|| ArchivedChat {
                    jid: text("chat").to_owned(),
                    phone_jid: (!phone.is_empty()).then(|| phone.to_owned()),
                })
            })
            .collect())
    }

    pub async fn groups(&self, token: &InstanceToken) -> EvoResult<Vec<Contact>> {
        let data = self
            .call(Method::GET, "/group/list", &token.0, None)
            .await?;
        let rows = data.as_array().cloned().unwrap_or_default();
        Ok(rows
            .iter()
            .filter_map(|row| {
                let jid = row.get("JID").and_then(Value::as_str)?;
                let name = row.get("Name").and_then(Value::as_str).unwrap_or("");
                Some(Contact {
                    jid: jid.to_owned(),
                    name: name.to_owned(),
                })
            })
            .collect())
    }

    /// The private journal after `after`; works while WhatsApp is offline.
    pub async fn chat_events(&self, token: &InstanceToken, after: &str) -> EvoResult<EventPage> {
        let mut url = self.url("/chat/events");
        // The server rejects an empty cursor; without one it starts at 0.
        if !after.is_empty() {
            url.query_pairs_mut().append_pair("after", after);
        }
        let (name, value) = key_header(&token.0);
        let response = self
            .http
            .get(url)
            .header(name, value)
            .timeout(MEDIA_TIMEOUT)
            .send()
            .await
            .map_err(map_error)?;
        let data = Self::finish(response).await?;
        serde_json::from_value(data).map_err(|e| EvoError::Invalid(e.to_string()))
    }

    /// Ask the phone for `count` messages older than `anchor` (a whatsmeow
    /// `MessageInfo`); they arrive later as a HistorySync event.
    pub async fn history_sync(
        &self,
        token: &InstanceToken,
        anchor: &Value,
        count: u32,
    ) -> EvoResult<()> {
        let body = json!({"messageInfo": anchor, "count": count});
        self.call(Method::POST, "/chat/history-sync", &token.0, Some(&body))
            .await
            .map(drop)
    }
}

fn str_field<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn sent_id(data: &Value, fallback: &str) -> EvoResult<String> {
    Ok(data
        .pointer("/Info/ID")
        .and_then(Value::as_str)
        .unwrap_or(fallback)
        .to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{
        body_json, header, method, path, query_param, query_param_is_missing,
    };
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn admin() -> AdminKey {
        AdminKey(Secret::new("admin-key"))
    }

    fn token() -> InstanceToken {
        InstanceToken(Secret::new("instance-token"))
    }

    async fn client(server: &MockServer) -> Client {
        Client::new(parse_base_url(&server.uri()).unwrap()).unwrap()
    }

    #[test]
    fn base_urls_require_https_except_loopback() {
        assert!(parse_base_url("https://evo.example.com/").is_ok());
        assert!(parse_base_url("http://127.0.0.1:8080").is_ok());
        assert!(parse_base_url("http://evo.example.com").is_err());
        assert!(parse_base_url("https://user:pw@evo.example.com").is_err());
        assert!(parse_base_url("https://evo.example.com/?apikey=x").is_err());
        assert_eq!(
            parse_base_url("https://evo.example.com/prefix/")
                .unwrap()
                .as_str(),
            "https://evo.example.com/prefix"
        );
    }

    #[tokio::test]
    async fn scopes_use_their_own_key() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/instance/all"))
            .and(header("apikey", "admin-key"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "message": "success",
                "data": [{"id": "u1", "name": "n", "token": "t", "connected": true, "jid": "1@s.whatsapp.net"}]
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/instance/status"))
            .and(header("apikey", "instance-token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "message": "success",
                "data": {"Connected": true, "LoggedIn": false, "Name": "Me"}
            })))
            .mount(&server)
            .await;
        let c = client(&server).await;
        let rows = c.instances(&admin()).await.unwrap();
        assert_eq!(rows[0].summary().id, "u1");
        assert_eq!(rows[0].token().unwrap().0.expose(), "t");
        assert!(!format!("{:?}", rows[0]).contains("\"t\""));
        let status = c.status(&token()).await.unwrap();
        assert!(status.connected && !status.logged_in);
        assert_eq!(status.name, "Me");
    }

    #[tokio::test]
    async fn archived_chats_keep_phone_jids() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/chat/settings"))
            .and(header("apikey", "instance-token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "message": "success",
                "data": [
                    {"chat": "1@lid", "archived": true, "phoneJid": "55@s.whatsapp.net"},
                    {"chat": "2@g.us", "archived": true},
                    {"chat": "3@g.us", "archived": false}
                ]
            })))
            .mount(&server)
            .await;
        let archived = client(&server)
            .await
            .archived_chats(&token())
            .await
            .unwrap();
        let jids: Vec<_> = archived
            .iter()
            .map(|a| (a.jid.as_str(), a.phone_jid.as_deref()))
            .collect();
        assert_eq!(
            jids,
            [("1@lid", Some("55@s.whatsapp.net")), ("2@g.us", None)]
        );
    }

    #[tokio::test]
    async fn expired_media_is_reported_as_gone() {
        let server = MockServer::start().await;
        Mock::given(path("/message/downloadmedia"))
            .respond_with(ResponseTemplate::new(500).set_body_json(json!({
                "error": "Failed to download image download failed with status code 403"
            })))
            .mount(&server)
            .await;
        let err = client(&server)
            .await
            .download_media(&token(), &json!({}))
            .await
            .unwrap_err();
        assert!(matches!(err, EvoError::MediaGone));
    }

    #[tokio::test]
    async fn errors_are_mapped_before_unwrapping() {
        let server = MockServer::start().await;
        Mock::given(path("/instance/status"))
            .respond_with(
                ResponseTemplate::new(401).set_body_json(json!({"error": "not authorized"})),
            )
            .mount(&server)
            .await;
        Mock::given(path("/instance/qr"))
            .respond_with(
                ResponseTemplate::new(500)
                    .set_body_json(json!({"error": "bad token=abcdefghijklmnop"})),
            )
            .mount(&server)
            .await;
        let c = client(&server).await;
        assert!(matches!(
            c.status(&token()).await,
            Err(EvoError::Unauthorized)
        ));
        match c.qr(&token()).await {
            Err(EvoError::Http { status, message }) => {
                assert_eq!(status, 500);
                assert!(!message.contains("abcdefghijklmnop"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn connect_sends_the_complete_configuration() {
        let row: InstanceRow = serde_json::from_value(json!({
            "id": "u1", "webhook": "http://hook:3000/x", "events": "MESSAGE,CALL",
            "rabbitmqEnable": "enabled", "natsEnable": ""
        }))
        .unwrap();
        let payload = connect_payload(Some(&row));
        assert_eq!(payload["websocketEnable"], "true");
        assert_eq!(payload["webhookUrl"], "http://hook:3000/x");
        assert_eq!(payload["rabbitmqEnable"], "enabled");
        assert_eq!(payload["natsEnable"], "false");
        let subscribe: Vec<&str> = payload["subscribe"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(subscribe.contains(&"CALL") && subscribe.contains(&"HISTORY_SYNC"));
        assert_eq!(subscribe.iter().filter(|s| **s == "MESSAGE").count(), 1);
        assert!(row.needs_connect());
        let ready: InstanceRow = serde_json::from_value(json!({
            "id": "u1", "connected": true, "websocketEnable": "true", "events": "ALL"
        }))
        .unwrap();
        assert!(!ready.needs_connect());

        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/instance/connect"))
            .and(header("apikey", "instance-token"))
            .and(body_json(connect_payload(None)))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(json!({"message": "success", "data": {}})),
            )
            .expect(1)
            .mount(&server)
            .await;
        client(&server)
            .await
            .connect(&token(), &connect_payload(None))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn sends_return_the_message_id_and_timeouts_are_ambiguous() {
        let server = MockServer::start().await;
        Mock::given(path("/send/text"))
            .and(body_json(json!({
                "number": "5511999999999", "text": "hi", "id": "LOCAL1",
                "quoted": {"messageId": "Q1", "participant": "1@s.whatsapp.net"}
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "message": "success", "data": {"Info": {"ID": "SERVER1"}}
            })))
            .mount(&server)
            .await;
        Mock::given(path("/message/edit"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(5)))
            .mount(&server)
            .await;
        let mut c = client(&server).await;
        c.timeout = Duration::from_millis(200);
        let quote = Quote {
            message_id: "Q1".into(),
            participant: "1@s.whatsapp.net".into(),
        };
        let id = c
            .send_text(&token(), "5511999999999", "hi", "LOCAL1", Some(&quote))
            .await
            .unwrap();
        assert_eq!(id, "SERVER1");
        assert!(matches!(
            c.edit(&token(), "1@s.whatsapp.net", "SERVER1", "x").await,
            Err(EvoError::Ambiguous)
        ));
    }

    #[tokio::test]
    async fn a_gateway_error_leaves_a_send_unknown() {
        let server = MockServer::start().await;
        Mock::given(path("/send/text"))
            .respond_with(ResponseTemplate::new(504))
            .mount(&server)
            .await;
        Mock::given(path("/message/edit"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        let c = client(&server).await;
        assert!(matches!(
            c.send_text(&token(), "5511999999999", "hi", "L1", None)
                .await,
            Err(EvoError::Ambiguous)
        ));
        assert!(matches!(
            c.edit(&token(), "1@s.whatsapp.net", "S1", "x").await,
            Err(EvoError::Http { status: 500, .. })
        ));
    }

    #[tokio::test]
    async fn journal_pages_are_read_with_the_instance_token() {
        let server = MockServer::start().await;
        Mock::given(path("/chat/events"))
            .and(query_param("after", "41"))
            .and(header("apikey", "instance-token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "message": "success",
                "data": {"events": [{"id": "42", "payload": {"event": "Message", "data": {}}}],
                         "nextCursor": "42", "hasMore": false}
            })))
            .mount(&server)
            .await;
        let page = client(&server)
            .await
            .chat_events(&token(), "41")
            .await
            .unwrap();
        assert_eq!(page.events[0].id, "42");
        assert_eq!(page.next_cursor, "42");
    }

    #[tokio::test]
    async fn force_reconnect_is_an_admin_call_on_the_instance_path() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/evo/instance/forcereconnect/u1"))
            .and(header("apikey", "admin-key"))
            .and(body_json(json!({"number": "5511999990000"})))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"message": "success"})))
            .expect(1)
            .mount(&server)
            .await;
        let base = parse_base_url(&format!("{}/evo/", server.uri())).unwrap();
        Client::new(base)
            .unwrap()
            .force_reconnect(&admin(), "u1", "5511999990000")
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn first_journal_read_sends_no_cursor() {
        let server = MockServer::start().await;
        Mock::given(path("/chat/events"))
            .and(query_param_is_missing("after"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "message": "success",
                "data": {"events": [], "nextCursor": "0", "hasMore": false}
            })))
            .mount(&server)
            .await;
        let page = client(&server)
            .await
            .chat_events(&token(), "")
            .await
            .unwrap();
        assert!(page.events.is_empty());
    }

    #[tokio::test]
    async fn an_upload_a_gateway_gave_up_on_may_have_been_sent() {
        let server = MockServer::start().await;
        for (number, status) in [("5511", 504), ("5512", 502), ("5513", 500)] {
            Mock::given(method("POST"))
                .and(path("/send/media"))
                .and(wiremock::matchers::body_string_contains(number))
                .respond_with(
                    ResponseTemplate::new(status).set_body_json(json!({"error": "upstream"})),
                )
                .mount(&server)
                .await;
        }
        let c = client(&server).await;
        let upload = || MediaUpload {
            kind: MediaKind::Image,
            bytes: vec![1, 2, 3],
            filename: "a.jpg".into(),
            mime: "image/jpeg".into(),
            caption: String::new(),
        };
        for number in ["5511", "5512"] {
            assert!(matches!(
                c.send_media(&token(), number, upload(), "L1", None).await,
                Err(EvoError::Ambiguous)
            ));
        }
        // The server itself refused: nothing was sent.
        assert!(matches!(
            c.send_media(&token(), "5513", upload(), "L1", None).await,
            Err(EvoError::Http { status: 500, .. })
        ));
    }

    fn sent(id: &str) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(json!({
            "message": "success",
            "data": {"Info": {"ID": id, "Timestamp": "2026-01-02T03:04:05Z"}}
        }))
    }

    #[tokio::test]
    async fn contacts_and_polls_are_sent_to_a_known_jid_as_it_is() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/send/contact"))
            .and(header("apikey", "instance-token"))
            .and(body_json(json!({
                "number": "1203@g.us", "id": "L1", "formatJid": false,
                "quoted": {"messageId": "Q1", "participant": "1@s.whatsapp.net"},
                "vcard": {"fullName": "Ana Silva", "organization": "", "phone": "5511988887777"}
            })))
            .respond_with(sent("S1"))
            .expect(1)
            .mount(&server)
            .await;
        for (max, question) in [(1, "One?"), (0, "Many?")] {
            Mock::given(method("POST"))
                .and(path("/send/poll"))
                .and(body_json(json!({
                    "number": "5511999999999", "id": "L2", "question": question,
                    "options": ["Yes", "No"], "maxAnswer": max
                })))
                .respond_with(sent("S2"))
                .expect(1)
                .mount(&server)
                .await;
        }
        let c = client(&server).await;
        let quote = Quote {
            message_id: "Q1".into(),
            participant: "1@s.whatsapp.net".into(),
        };
        let id = c
            .send_contact(
                &token(),
                "1203@g.us",
                "Ana Silva",
                "5511988887777",
                "L1",
                Some(&quote),
            )
            .await
            .unwrap();
        assert_eq!(id, "S1");
        let options = ["Yes".to_owned(), "No".to_owned()];
        for (multiple, question) in [(false, "One?"), (true, "Many?")] {
            let id = c
                .send_poll(
                    &token(),
                    "5511999999999",
                    question,
                    &options,
                    multiple,
                    "L2",
                )
                .await
                .unwrap();
            assert_eq!(id, "S2");
        }
    }

    #[tokio::test]
    async fn poll_votes_name_the_poll_and_its_author() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/message/pollvote"))
            .and(body_json(json!({
                "number": "1203@g.us", "pollId": "P1", "fromMe": false,
                "participant": "5521@s.whatsapp.net", "options": ["Yes"]
            })))
            .respond_with(sent("V1"))
            .expect(1)
            .mount(&server)
            .await;
        // Our own poll, and a vote withdrawn.
        Mock::given(method("POST"))
            .and(path("/message/pollvote"))
            .and(body_json(json!({
                "number": "5521@s.whatsapp.net", "pollId": "P2", "fromMe": true, "options": []
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": {}})))
            .expect(1)
            .mount(&server)
            .await;
        let c = client(&server).await;
        let at = c
            .poll_vote(
                &token(),
                "1203@g.us",
                "P1",
                false,
                "5521@s.whatsapp.net",
                &["Yes".to_owned()],
            )
            .await
            .unwrap();
        assert_eq!(at, 1767323045);
        let before = chrono::Utc::now().timestamp();
        let at = c
            .poll_vote(&token(), "5521@s.whatsapp.net", "P2", true, "", &[])
            .await
            .unwrap();
        // Without the server's time, ours.
        assert!(at >= before);
    }

    #[tokio::test]
    async fn poll_results_are_read_outside_the_data_envelope() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/polls/P1/results"))
            .and(header("apikey", "instance-token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "pollMessageId": "P1", "totalVotes": 1, "votes": [{
                    "voterJid": "5521:4@s.whatsapp.net", "selectedOptions": ["ab"],
                    "votedAt": "2026-01-02T03:04:05Z"}]
            })))
            .mount(&server)
            .await;
        // A poll nobody voted in, and a server without the route.
        Mock::given(path("/polls/P2/results"))
            .respond_with(
                ResponseTemplate::new(404)
                    .set_body_json(json!({"error": "No votes found for this poll"})),
            )
            .mount(&server)
            .await;
        Mock::given(path("/polls/P3/results"))
            .respond_with(
                ResponseTemplate::new(500).set_body_json(json!({"error": "database is down"})),
            )
            .mount(&server)
            .await;
        let c = client(&server).await;
        assert_eq!(
            c.poll_votes(&token(), "P1").await.unwrap(),
            [PollVote {
                voter: "5521@s.whatsapp.net".into(),
                options: vec!["ab".into()],
                ts: 1767323045
            }]
        );
        assert!(matches!(
            c.poll_votes(&token(), "P2").await,
            Err(EvoError::NotFound)
        ));
        assert!(matches!(
            c.poll_votes(&token(), "P3").await,
            Err(EvoError::Http { status: 500, message }) if message == "database is down"
        ));
    }

    #[tokio::test]
    async fn button_replies_say_what_was_chosen() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/message/buttonreply"))
            .and(body_json(json!({
                "number": "1203@g.us", "id": "B1", "participant": "5521@s.whatsapp.net",
                "type": "template", "buttonId": "u", "displayText": "Upgrade", "index": 1,
                "quotedText": "Your plan is ready"
            })))
            .respond_with(sent("R1"))
            .expect(1)
            .mount(&server)
            .await;
        // The id of the reply is the server's: without one the send is unknown.
        Mock::given(method("POST"))
            .and(path("/message/buttonreply"))
            .and(body_json(json!({
                "number": "5521@s.whatsapp.net", "id": "B2", "type": "list", "buttonId": "1",
                "displayText": "Mon", "index": 0, "quotedText": ""
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": {}})))
            .mount(&server)
            .await;
        let c = client(&server).await;
        let answer = ButtonAnswer {
            id: "B1",
            participant: "5521@s.whatsapp.net",
            kind: "template",
            button_id: "u",
            text: "Upgrade",
            index: 1,
            quoted: "Your plan is ready",
        };
        assert_eq!(
            c.button_reply(&token(), "1203@g.us", &answer)
                .await
                .unwrap(),
            "R1"
        );
        let answer = ButtonAnswer {
            id: "B2",
            participant: "",
            kind: "list",
            button_id: "1",
            text: "Mon",
            index: 0,
            quoted: "",
        };
        assert!(matches!(
            c.button_reply(&token(), "5521@s.whatsapp.net", &answer)
                .await,
            Err(EvoError::Invalid(_))
        ));
    }
}
