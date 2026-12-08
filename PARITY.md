# FastZap: WhatsApp Web vs Evolution Go — Parity & Gap Report

Table-dense parity audit comparing WhatsApp Web and Evolution Go modes.
Severity: **None** = equivalent; **Partial** = works with visible loss;
**Blocked** = impossible without a server/protocol change; **Major** = possible
but absent.

Evidence refs are `file:line` at commit `9323fe2`.

> [!WARNING] Baseline note (read before using the refs)
> The working tree is **dirty**: `src-tauri/src/evolution/model.rs` and
> `src-tauri/src/evolution/store.rs` carry an in-flight change (new
> `MessageKind::Event`/`Invite`, `ReplyKind`/`ButtonReply`, `SharedContact`,
> `PollOption` with votes, schema v10 + `poll_votes` table). The auditors read
> a tree already shifted by it, so many of their `model.rs`/`store.rs` line
> numbers are **+80..+100** off. Every ref below was re-resolved against
> `HEAD` (`git show HEAD:<path>`) unless tagged *(worktree)*. Re-verify line
> numbers after the change lands.

## Executive Summary

| Section | None | Partial | Blocked | Major | Total |
|---|---|---|---|---|---|
| 1.1 Special message rendering | 1 | 13 | 2 | 15 | 31 |
| 1.2 Chat management | 1 | 2 | 3 | 5 | 11 |
| 1.3 Composer & sending | 1 | 5 | 0 | 8 | 14 |
| 1.4 Account lifecycle & connectivity | 4 | 3 | 2 | 2 | 11 |
| 1.5 Desktop integrations | 2 | 11 | 0 | 5 | 18 |
| 1.6 Settings / UI truthfulness | 2 | 9 | 0 | 0 | 11 |
| **Total** | **11** | **43** | **7** | **35** | **96** |

- **Docs drift (§2):** 20 items (`D1`–`D20`) in `docs/parity.md`.
- **Bugs found during audit (§3):** 17 confirmed bugs (`B1`–`B17`).

**In-flight worktree changes vs HEAD `9323fe2`:**
- Uncommitted backend/IPC work adds `evo_poll_vote`, `evo_send_poll`, `evo_send_contact`, `evo_button_reply`, `evo_contacts`, and `evo_poll_refresh`.
- `src-tauri/src/evolution/model.rs` and `store.rs` introduce `MessageKind::Event`/`Invite`, `ReplyKind`/`ButtonReply`, `SharedContact`, `PollOption` with votes, and schema v10 (`poll_votes` table).
- Generated TypeScript bindings (`src/lib/ipc/generated/`) have not yet been regenerated for these uncommitted types, so `HEAD` refs remain the baseline for this report.

## Status after the follow-up (working tree, not committed)

The audit above describes `9323fe2`. The rows and bugs below were acted on
afterwards; everything else still stands. `docs/parity.md` lists what remains.

| Item | Outcome |
|---|---|
| §1.1 Location, Contacts, Polls (display, voting, creation), quick replies | **Done**: cards, votes from `GET /polls/{id}/results`, `evo_poll_vote`, `evo_send_poll`, `evo_send_contact`, `evo_button_reply` |
| §1.1 Text & markdown, `www.` links | **Done**: `format.ts::textParts` (`*`, `_`, `~`, `` ` ``, ``` blocks) |
| §1.1 Mentions (display), Forwarded (label) | **Done**: `ChatMessage.mentions`/`forwarded`, schema 11; no autocomplete, no forward action |
| §1.1 Business lists, copy codes | **Done**: section titles, row descriptions, one-click copy |
| §1.1 Reactions | **Partly**: own reaction highlighted and toggled; the pill keeps one total, as WhatsApp shows it (B10 is not a bug) |
| §1.1 Receipts tooltip | **Done**: named state instead of the enum string |
| §1.1 System messages | **Partly**: events and group invitations are cards; poll votes and event answers no longer show as unsupported |
| §1.3 Drafts | **Partly**: kept per chat while the app runs, not across restarts |
| §1.3 Poll / contact send | **Done**; location send is absent on WhatsApp Web too |
| §1.3 Retry failed sends | **Done** for files, contacts and polls (B2) |
| §1.4 Logout | **Done**: "Unlink WhatsApp" in the chat list menu (B12) |
| §1.5 Deep links, `Ctrl+M` with a message | **Done** for links to a number |
| §1.5 Zoom, `Ctrl+N`, `Escape` | **Done** for the native chat (B11) |
| §1.5 Withdraw notification on read, audio mute | **Done** (withdrawal on Linux) |
| §1.6 User-Agent, "Sync profile photo" on Evolution Go | **Done** (B6, B7) |
| B1, B3, B4, B9 | **Fixed** |
| B5 | **Not a bug**: an unmerged LID chat is stored under the LID it was opened with, and `follow_merged_chat` moves the open chat before `notify` compares it |
| B8 | **Left**: a dropped file is checked against the 100 MB limit when it is sent; only the early warning and thumbnail are missing |
| B13 | **Left**: `theme_fallback` is unused code on the WhatsApp Web side |
| B14 | **Left**: the missing `e.repeat` guard in `bridge.js` is a documented exception (`AGENTS.md`) |
| B15 | **Left, documented**: applying the WhatsApp Web proxy to the Evolution Go server is a product decision (a server on the LAN or loopback would break); `docs/parity.md` now says the traffic is direct |
| B16, B17 | **Left**: presence is still not shown; a 404 on the journal is read as a server without it until the session restarts |
| §2 D1–D3, D14, D15, D17, D18, D20 and the Evolution paragraph | **Fixed** in `docs/parity.md` |

## Method

Audited at HEAD `9323fe2`, committed `2026-12-01T10:16:42-03:00`, spec written
`2026-12-08T13:17Z`.

| Layer | Modules read |
|---|---|
| Evolution Go backend | `src-tauri/src/evolution/{model,store,client,ws,mod}.rs`, `commands/evolution.rs`, `upload.rs`, `accounts/`, `notifications/`, `tray/` |
| Evolution Go frontend | `src/lib/evolution/{Conversation,ChatView,VoiceMessage,PairingPanel,SetupDialog,QuotedMessage}`, `format.ts`, `voice.ts`, `paste.ts` |
| IPC / types | `src/lib/ipc/index.ts`, `src/lib/ipc/generated/*` |
| WhatsApp Web webviews | `src-tauri/src/webview/{manager,stage,scripts,navigation,deeplink,file_drop,clipboard,unread}.rs`, `scripts/*.js`, `commands/bridge.rs`, `capabilities/whatsapp-remote.json` |
| Shell / platform | `src-tauri/src/app/{actions,effects,lifecycle,panel,events}.rs`, `settings/`, `spellcheck/`, `customizations/`, `downloads/`, `proxy.rs`, `permissions.rs` |
| Docs | `docs/parity.md` (129 lines), `docs/architecture.md`, `CHANGELOG.md` |

Spot-checked independently for this spec (18 checks, all confirmed except the
two marked **UNVERIFIED** or **REFUTED** in §3):
`MessageKind` at HEAD, `evo_retry` kind gate, `Status::from_web`, `send_media`
error mapping, `Client::new` (no proxy), `messages()` paging predicate,
`SCHEMA` version, `albumMessage` handling, `pollUpdateMessage`, `PLAN`/`PLAIN`
table, `performance.SUPPORTED` set, `persistent_cookies` readers,
`scroll_animator` -> `manager.rs:486`, `AccountEditDialog` kind gate,
`contextMenu.ts` kind gate, `actions::change_zoom` kind gate,
`open_chat_by_number` Evo branch, `onUiAction`/`new_chat` routing,
`evolution.logout` callers, `close_web` callers, `theme_fallback` callers,
`spellcheck::apply_all` labels, evo IPC allow-list in
`capabilities/default.json`.

---

## 1. Gap matrix

### 1.1 Special message rendering

| Area | WhatsApp Web behavior | Evolution Go behavior | Severity | Evidence (file:line) |
|---|---|---|---|---|
| Text & markdown | Full Lexical composer + WhatsApp markdown (`*b*`, `_i_`, `~s~`, ``` ```code``` ```, quotes, lists); renders identically to the phone | Plain `pre-wrap` text; `linkParts()` extracts only `\bhttps?://` | **Major** | `src/lib/evolution/format.ts:90-101`; `src/lib/evolution/Conversation.svelte:664-667,1125` |
| Links & link previews | Auto-links `www.`, bare domains, `tel:`, `mailto:`; rich preview card (title, description, thumbnail) | Only `http(s)://` becomes a link; preview metadata (`matchedText`, `canonicalURL`, `title`, `description`) is dropped at parse | **Major** | `src-tauri/src/evolution/model.rs:507-512` (HEAD `evolution/model.rs` `content()` text branch); `format.ts:90-101` |
| Mentions | `@` autocomplete in composer; styled tappable mention chips | `mentionedJID`/`groupMentions` never parsed; `@digits`/`@lid` render verbatim; no autocomplete | **Major** | `evolution/model.rs` `contextInfo` not read (HEAD `quote_in` only); `src/lib/ipc/generated/ChatMessage.ts` has no `mentions` |
| Replies / quotes | Quote box with media thumbnail, tap to jump | Quote box with author + 3-line clamped text; no media thumbnail, no click-to-jump | **Partial** | `src/lib/ipc/generated/QuotedMessage.ts:7-19`; `Conversation.svelte:605-612` |
| Forwarded | "Forwarded" / "Forwarded many times" badge; multi-select forward | `isForwarded`/`forwardingScore` never parsed; no badge, no forward action | **Major** | `evolution/model.rs` `unwrap` (HEAD `:305-320`) reads `contextInfo` not at all; no forward IPC in `capabilities/default.json:85-111` |
| Edited | "Edited" marker, edit own text/media caption | `edited` flag + `t("edited")` in meta; edit limited to `kind == "text"` | **Partial** | `Conversation.svelte:541,716`; `commands/evolution.rs:784-813` |
| Deleted / revoked | "This message was deleted", both directions, admin delete | Own sent only via `/message/delete`; revoked row shows "This message was deleted", hides menu/react | **Partial** | `Conversation.svelte:613-614,597,688`; `commands/evolution.rs:817-838` |
| View-once | Blurred, opens once, no save | Wrapper unwrapped, flag discarded; media stays cached and re-openable | **Major** | `evolution/model.rs:305-320` (`viewOnceMessage*` wrappers unwrapped, flags lost) |
| Disappearing | Timer UI + auto-expire | `ephemeralMessage` unwrapped, expiry discarded; nothing ever expires | **Major** | `evolution/model.rs:305-320`; no `expiration` on `ChatMessage.ts` |
| Images | Gallery with zoom/pan, swipe, backdrop close, copy image | Single `<img>` in a minimal lightbox; no zoom/pan/gallery; no album grid | **Partial** | `Conversation.svelte:616-620,815-825,1193-1205` |
| Albums | 2x2 / 3x2 grid in one bubble | Opener dropped correctly, but siblings render as **separate** bubbles (no grouping id on `ChatMessage`) | **Partial** | `evolution/model.rs:601-612` (opener `Content{album:true}`); `evolution/model.rs:777` (`album` -> no event); `ChatMessage.ts` has no `album` field |
| Videos / PTT video | Poster + inline playback, PTV round bubble | `ptvMessage` collapses into `Video`; `<video>` after a manual click; PTV/`gifPlayback` flags not exposed | **Partial** | `evolution/model.rs:331-344` (`ptvMessage` -> `Video`); `Conversation.svelte:627-638` |
| GIFs | Autoplay looping without sound | `gifPlayback` dropped; rendered as a file/document | **Major** | `evolution/model.rs:331-344`; `upload.rs:23-53` (`.gif` sent as `Document`) |
| Documents / PDF | Type icon, size, inline PDF view, click behavior setting | Filename only (name = kind when empty); `mime` unused; `pdf_click_behavior` not applied | **Partial** | `Conversation.svelte:652-657`; `ChatView.svelte:31`; `settings/pages/LanguageDownloads.svelte:147-202` |
| Voice notes — render | Waveform, duration, speed, "played" blue mic, scrub | Waveform (40 bars, flat 0.3 fallback), duration, scrub, 1x/1.5x/2x, auto-advance; no "played"; speed resets per message; non-PTT loses filename | **Partial** | `src/lib/evolution/voice.ts:5,27-39`; `VoiceMessage.svelte:45,54,115-142,169`; `Conversation.svelte:475-479` |
| Voice notes — recording | Mic button, hold-to-record, slide to cancel, waveform preview | None: no `MediaRecorder`/`getUserMedia` anywhere in `src/lib/evolution/` | **Major** | no match for `MediaRecorder` in `src/lib/evolution/`; composer is `Conversation.svelte:778-809` |
| Stickers (static/animated/Lottie) | WebP static, animated WebP, Lottie | `stickerMessage` -> `Sticker`; rendered by webview `<img>`; **Lottie unsupported** (`isLottie`/`isAnimated` not exposed); cannot send stickers | **Partial** | `evolution/model.rs:338`; `Conversation.svelte:616-626,1213-1215` |
| Location / live location | Static map card, "Open in maps", live tracking | Name-or-`"lat, lng"` text pill; coords dropped when a `name` exists; no map, no live | **Major** | `evolution/model.rs:513-520` (`Location` body); `evolution/model.rs:339-340`; `Conversation.svelte:659-662` |
| Contacts / vCard | Avatar, name, "Message", "Save contact", multi-contact | `displayName` text pill only; `vcard` and `contacts[]` discarded | **Major** | `evolution/model.rs:521` (`contactMessage` body = `displayName`); `Conversation.svelte:659-662` |
| Polls — display | Question + options + vote counts + bars + voter list | Question + passive radio-style labels; no counts, no bars, no voters | **Major** | `Conversation.svelte:675-685,1334-1348`; `evo_retry`-era `MessageButton.ts` = `{text,url}` |
| Polls — voting | Tap to vote / unvote, multi-select | Not possible: `pollUpdateMessage` falls through to `Unsupported` | **Blocked** | `evolution/model.rs:601-612` head of `content()`; no `pollUpdateMessage` match |
| Polls — creation | Create poll (question, options, multi-select) | None | **Major** | no poll send in `commands/evolution.rs`; `capabilities/default.json:85-111` |
| Business: URL buttons | Opens in browser / in-app | `<a href>` with external icon | **None** | `Conversation.svelte:678-679`; `evolution/model.rs:422-430` |
| Business: quick replies | Sends the reply | Inert grey `<span>` label | **Major** | `Conversation.svelte:680-682`; `evolution/model.rs:533-600` |
| Business: lists / sections | Section title + rows with descriptions | Rows flattened to labels; section titles + descriptions discarded | **Partial** | `evolution/model.rs:570-582` |
| Business: copy codes / OTP | One-tap copy | Rendered as `"{label}: {code}"` text | **Major** | `evolution/model.rs:451-453` |
| Business: catalogs / carts / orders / payments | Full commerce UI | Dropped (`ShopStorefrontMessage`, `CollectionMessage`, `CarouselMessage.cards`, `PaymentInfo`, `single_select`) | **Blocked** | `evolution/model.rs:486-504`; commerce payloads not matched |
| Reactions | Per-emoji counts, full picker, toggle own, "who reacted" | Per-emoji chips + **one summed** count; 6 hardcoded quick reactions; `class:own` has no CSS rule; no toggle-off; no voter popup | **Partial** | `Conversation.svelte:49,691-707` |
| Receipts / ticks (incl. played) | sent/delivered/read/**played** (blue mic), tooltip timestamps, message info | clock/check/checks/read; `from_web` collapses WhatsApp `5` (played) into `Read`; tooltip is the raw enum string | **Partial** | `evolution/model.rs:115-121` (`Status::from_web`, HEAD); `format.ts:41-43`; `Conversation.svelte:544` |
| System / protocol messages | Centered banners: security code, member added, call, timer change | No `system`/`protocol` kind; all dropped by `parse` | **Major** | `evolution/model.rs:734-752` (only `PROTOCOL_REVOKE`/`PROTOCOL_EDIT` handled) |
| Unsupported messages | "You can't view this" with reason | Generic pill, `alert` icon, still offers Reply / React / Copy | **Partial** | `Conversation.svelte:597,658-662,688,709-715`; `format.ts:22` |

### 1.2 Chat management

| Area | WhatsApp Web behavior | Evolution Go behavior | Severity | Evidence (file:line) |
|---|---|---|---|---|
| Search | Full-text across chats **and** messages, `Ctrl+F` in-chat | Substring on `c.name` only; no message search, no shortcut | **Major** | `ChatView.svelte:58-66,273-279`; `src/lib/shell/shortcuts.ts:8-50` has no search action |
| Filters | All / Unread / Favorites / Groups / Lists / Contacts | All / Unread (badge) / Groups | **Partial** | `ChatView.svelte:26,59-60,280-292` |
| Archive / pin / mute / mark-unread / delete chat | All available; archive syncs to phone | **None**; Archived is a read-only mirror polled every 5 min | **Major** | `ChatView.svelte:294-305,308,368`; `src-tauri/src/evolution/mod.rs:47` (`ARCHIVED_REFRESH`) |
| Group creation / admin / info | Create, add/remove, invite link, subject, exit | None; `/group/list` read once per `Online`, participants ignored | **Major** | `src-tauri/src/evolution/mod.rs:572-578,642-667`; no group IPC in `capabilities/default.json:85-111` |
| Status / Stories | Full viewer + composer | Dropped at parse (`status@broadcast`) | **Blocked** | `evolution/model.rs:853-861,945-947` |
| Channels / Newsletters | Full feed | `Newsletter*` -> `Event::Other`, ignored | **Blocked** | `evolution/mod.rs:919` |
| Communities | Full surfaces | Absent | **Blocked** | no community parsing in `evolution/model.rs` |
| Calls | Unsupported on WA Web too (documented gap) | `CallOffer`/`CallTerminate`/`CallAccept` -> `Event::Other`; no UI | **None** (parity of absence) | `docs/parity.md:79`; `evolution/model.rs:1036`; `mod.rs:919` |
| Contacts / profile | Profile edit, about, privacy, block | Contact list fetched, no profile editing, no block | **Major** | `evolution/mod.rs:642-667` |
| Disappearing timer | Per-chat toggle | None | **Major** | `evolution/model.rs:305-320` (flag dropped); no IPC |
| Starred / pinned messages | Star, pin in chat | None | **Partial** | `pinInChatMessage`/`keepInChatMessage` -> `Unsupported` (`evolution/model.rs:613` head) |

### 1.3 Composer & sending

| Area | WhatsApp Web behavior | Evolution Go behavior | Severity | Evidence (file:line) |
|---|---|---|---|---|
| Text send keys | Enter sends, Shift+Enter newline | Enter (not IME) and Ctrl+Enter send, Shift+Enter newline | **None** | `Conversation.svelte:398-402` |
| Drafts persistence | Draft kept per chat across restarts | Draft/reply/editing/attachments wiped on every chat and account switch | **Major** | `Conversation.svelte:151-170`; `+page.svelte:369` (`{#key active.id}`) |
| Emoji picker | Search, categories, recents, skin tones | 62 hardcoded emoji in a 6-col grid | **Partial** | `Conversation.svelte:50-53,746-752` |
| Sticker / GIF send | Sticker packs, GIF search | None | **Major** | no sticker/GIF send in `commands/evolution.rs`; `upload.rs:23-53` |
| Voice recording | Hold-to-record PTT | None | **Major** | no `MediaRecorder` in `src/lib/evolution/` |
| Poll / location / contact send | All available | None | **Major** | `capabilities/default.json:85-111` (no such command) |
| Mention autocomplete | `@` in groups | None | **Major** | no `mentions` on `ChatMessage.ts` |
| Forwarding | Multi-select, "Forward to…" | None | **Major** | no forward IPC |
| Formatting toolbar | Bold/italic/strike/mono/code | None | **Partial** | `Conversation.svelte:778-809` (no toolbar) |
| Attachments — multi-file / limits | Attach picker, 2 GB document limit, thumbnails | Paste/queue multiple with per-item remove; 100 MiB cap; paperclip sends immediately, no staging | **Partial** | `Conversation.svelte:94-112,314-379`; `upload.rs:10` (`MAX_UPLOAD`) |
| Upload robustness | Automatic retry, per-item progress | Whole file in RAM, no progress, no retry for media | **Major** | `upload.rs`; `commands/evolution.rs:539-544` (`evo_retry` text-only) |
| Retry failed sends | Tap to retry any message | `evo_retry` rejects everything but `kind == Text`; media can only be *discarded* | **Major** | `commands/evolution.rs:539-544`; `Conversation.svelte:717-726` |
| Edit / delete scope | Any own message, 15-min window enforced | Own text only, `>= Sent`; no caption edit, no local window check; no "delete for me" | **Partial** | `commands/evolution.rs:784-838`; `evolution/model.rs:740-752` |
| Paste / drag-drop limits asymmetry | Uniform | Pasted files get the 100 MB check + thumbnail, **dropped files get neither** | **Partial** (bug) | `Conversation.svelte:106-111` vs `:362-379`; `paste.ts:2,22-30` |

### 1.4 Account lifecycle & connectivity

| Area | WhatsApp Web behavior | Evolution Go behavior | Severity | Evidence (file:line) |
|---|---|---|---|---|
| Pairing | QR only | QR, phone code, passkey handoff, relink (`evo_reconnect`) | **None** | `PairingPanel.svelte`; `commands/evolution.rs:267-318` |
| Logout from the app | "Log out" in WA Web settings | `evo_logout` exists but **is never called** by any UI | **Major** | `src/lib/ipc/index.ts:157`; zero callers in `src/` |
| Reconnect / ban states | WA Web own reconnect UI | `Link::Disconnected/LoggedOut/Banned` handled, `forcereconnect`, backoff 1s..60s | **None** | `evolution/model.rs:229-234`; `mod.rs:591-638`; `ws.rs:29-31` |
| History sync / load older | Infinite scroll from local store | `evo_load_older` -> `/chat/history-sync` `count: 50`, fire-and-forget, no timeout/failure signal | **Partial** | `commands/evolution.rs:975-987`; `client.rs:829-839` |
| Journal / WS reliability | n/a | WS 20s ping, 65s silence watchdog; journal poll 30s (resumes from cursor) | **None** | `ws.rs:29`; `mod.rs:50,457-470` |
| Journal server without `PRIVATE_CHAT_HISTORY` | n/a | Events lost while offline are unrecoverable; 404 disables the journal permanently for the session | **Blocked** | `mod.rs:725-728`; `mod.rs:731-746` |
| Media retry on expired CDN | "Tap to retry" re-requests | `403/404/410` -> `EvoError::MediaGone`, dead end (no PDO/retry receipt) | **Blocked** | `client.rs:334-347`; no `sendMediaRetryReceipt` in `client.rs` |
| Media delivery to UI | Native blob streaming | Whole file read into RAM, returned as `data:<mime>;base64` over IPC; no eviction | **Partial** | `commands/evolution.rs:840-971` |
| Storage / cache | Managed by WA Web | SQLite WAL per account; media cache only cleared on rebind/delete | **None** | `store.rs:22-90`; `mod.rs:556-562` |
| Proxy | `settings.proxy` applied to every `wa-*`/`popup-*` webview | **Not applied at all**: plain `reqwest::Client` + `tokio_tungstenite` | **Major** | `client.rs:359-366` (`Client::new`); `proxy.rs` used only by `webview/manager.rs:305-307` |
| Server model | n/a | Single-owner admin key; `BIND_SERVER`/`BIND_OWNER` change wipes all local chats/media | **Partial** (documented) | `mod.rs:528-548`; `secrets.rs:13-19` |

### 1.5 Desktop integrations

| Area | WhatsApp Web behavior | Evolution Go behavior | Severity | Evidence (file:line) |
|---|---|---|---|---|
| Notification click -> open chat | Works on Linux (D-Bus) and Flatpak portal | Works on Linux; `Backend::System` on Win/macOS returns no click | **Partial** | `notifications/mod.rs:257-271,331-337`; `evolution/mod.rs:1021-1081` |
| Notification avatar | Contact photo from the notification shim | Always the app icon (`icon: None`) | **Partial** | `evolution/mod.rs:1053` |
| Withdraw notification on read/open | Linux: `close_web` on read/exit | `close_web` is never called from `evolution/` | **Partial** | `notifications/mod.rs:277`; only caller `commands/bridge.rs:279` |
| Tray / unread badge | `wa_title_changed` -> `UnreadRegistry` | `refresh_unread` feeds the same registry | **None** | `evolution/mod.rs:982-993`; `effects.rs:180-184` |
| Deep links `whatsapp://` / `wa.me` | Navigates the WA webview | `web_account()` **skips** `EvolutionGo` entirely | **Major** | `app/lifecycle.rs:120-135`; `app/actions.rs:197-205` |
| `Ctrl+M` open chat by number | Opens WA Web `/send?phone=&text=` | Works **only** with an empty message; otherwise errors | **Partial** | `commands/webview.rs:85-89` |
| Zoom (`Ctrl+0/+/-`, per-account) | Applied to the account webview | `change_zoom` returns early for non-Web; `Account.zoom` is dead on Evo | **Major** | `app/actions.rs:218-226`; `commands/accounts.rs:44-49` |
| Spellcheck / context menu | Hunspell + custom context menu (Linux) | `apply_all` iterates `wa-*` labels only; `ui` webview untouched | **Major** | `spellcheck/mod.rs:121-125` |
| Custom CSS / JS | Per-account injection | None; page is `webOnly` but still targets Evo accounts when WA is enabled | **Major** | `customizations/mod.rs:281-286`; `settings/pages.ts:32`; `Customizations.svelte:89-90` |
| Permissions (mic/cam/location) | Linux WebKitGTK interception | Not applicable (no page), but settings still shown when WA is on | **None** | `permissions.rs:95-225` |
| Audio mute (`system.audio_muted`) | Mutes `wa-*`/`popup-*` media (Linux) | Does **not** mute the in-UI `<audio>` | **Partial** | `webview/manager.rs:553-566` |
| Theme | Injected ThemeController | Inherits app CSS theme; `Ctrl+Alt+1/2/3` still no-op on Evo | **Partial** | `app/actions.rs:94-105`; `src/app.css` |
| QuickAccounts selector | Injected in the WA left rail | Listed as a target, but no entry point from the native chat UI | **Partial** | `webview/scripts/theme_controller.js:108-455`; `commands/bridge.rs:192-243` |
| Floating panel | Lists all accounts | Same list; no account-kind badge, no Evo connection state, no DND dot | **Partial** | `src/routes/panel/+page.svelte` |
| Grid / overview (`Ctrl+G`) | Cards | Same cards; no Evo connection state or kind badge | **Partial** | `AccountsOverview.svelte` |
| Shortcuts | 21 WA shortcuts + local | `Ctrl+P/W/Q/G/J/U/1..9/F11` work; `F5`, `Ctrl+N`, `Escape`, `Ctrl+Shift+V`, zoom keys silently no-op | **Major** | `src/lib/shell/shortcuts.ts:8-50`; `app/actions.rs:104-120`; `+page.svelte:175-201` |
| Downloads flow | Prompt + history shared | `save_native` shares history but bypasses `multiple_download_permission` | **Partial** | `downloads/mod.rs:304,387-427` |
| PDF click behavior | `pdf_click_controller.js` | Ignored (webview-only script) | **Partial** | `webview/scripts/pdf_click_controller.js`; no Evo equivalent |

### 1.6 Settings / UI truthfulness

| Area | WhatsApp Web behavior | Evolution Go behavior | Severity | Evidence (file:line) |
|---|---|---|---|---|
| Performance page | 5 of 23 options real | Same, but the page says nothing about which apply to Evo (`wa-*` only, `ui` excluded) | **Partial** | `settings/pages/Performance.svelte:18-24`; `webview/manager.rs:486,500-517` |
| `persistent_cookies` | Shown enabled, does nothing | Same | **Partial** (doc bug) | `Performance.svelte:177-183`; no readers of `performance.persistent_cookies` in `src-tauri/src` |
| Appearance: `resizable_chat_list_enabled`, `compact_chat_list`, `integrated_account_selector_enabled` | Apply to WA webview | Shown unchanged, no effect on `ChatView` | **Partial** | `Appearance.svelte:54-69,147-152`; `ChatView.svelte:409` (hardcoded grid) |
| Language & Downloads: `pdf_click_behavior`, `multiple_download_permission`, Hunspell | WA-only | Still shown when `whatsapp_web_enabled == false` | **Partial** | `LanguageDownloads.svelte:90-133,147-202` |
| Account edit dialog: User-Agent + "restart" notice | WA-only | Shown for `evolution_go` accounts too | **Partial** (bug) | `accounts/AccountEditDialog.svelte:186-200` (no kind gate; only `:176` is gated) |
| "Sync profile photo" in context menu | WA-only | Offered for `evolution_go` in sidebar + grid menus | **Partial** (bug) | `accounts/contextMenu.ts:15-19` vs `AccountEditDialog.svelte:176` |
| Add account (`Ctrl+U`) | Creates a WA account | When WA is enabled, silently creates a **WhatsApp Web** account even if the user wants Evo | **Partial** | `+page.svelte:183-192` |
| Shortcuts dialog | 21 WA shortcuts | Lists all 21 unconditionally; most are inert in the native chat | **Partial** | `shortcuts/ShortcutsDialog.svelte:7-29` |
| Account-kind labels | n/a | No kind badge in sidebar, panel or grid; Evo accounts look like WA accounts | **Partial** | `AccountsOverview.svelte`; `panel/+page.svelte` |
| Archive copy | n/a | Honest inline note (good example of truthful UI) | **None** | `ChatView.svelte:368` |
| `dont_use_native_dialog` | Inert (documented) | Inert | **None** | `settings/mod.rs:205,226`; `SystemStartup.svelte:65-70` |

---

## 2. Docs drift (`docs/parity.md`, 129 lines)

| # | Line | Claim | Reality | Status | Code ref |
|---|---|---|---|---|---|
| D1 | `:19` | Built-in switcher lives in `webview/scripts/quick_accounts.js` | File does not exist; `QuickAccountsController` is inside `theme_controller.js` | **WRONG** | `src-tauri/src/webview/scripts/theme_controller.js:108-455`; `ls src-tauri/src/webview/scripts/` |
| D2 | `:58` | `persistent_cookies` takes effect | Never read outside settings/migration; the toggle is disabled in the UI | **WRONG** | `settings/pages/Performance.svelte:177-183`; only hits are `settings/mod.rs:323,351,553` + `migration/mod.rs:324` |
| D3 | `:58` | List of effective options omits two that work | `scroll_animator` and `ctrl_arrow_visual_navigation_fix` do take effect | **MISSING** | `webview/manager.rs:486`; `webview/scripts.rs:31-34` |
| D4 | `:59` | "Evolution Go account (new)" gets one sentence | Understates the mode: no drafts, no logout, no proxy, no zoom, no spellcheck, no shortcuts | **MISSING** | see §1.3-1.5 |
| D5 | `:107-129` | Evo paragraph: no mention of view-once/disappearing being **silently ignored** | Both wrappers unwrapped and flags discarded; view-once media re-openable | **MISSING** | `evolution/model.rs:305-320` |
| D6 | `:107-129` | No mention that **forwarded** badges and **mentions** are invisible | `isForwarded`/`forwardingScore`/`mentionedJID` never parsed | **MISSING** | `evolution/model.rs:305-320`; `ChatMessage.ts` |
| D7 | `:113-114` | "voting in polls (FastZap shows the question and options, without votes)" | Correct, but omits that a **vote cast elsewhere arrives as an unsupported message** (`pollUpdateMessage`) | **PARTIAL** | `evolution/model.rs:601-612` |
| D8 | `:115-116` | "Business-message buttons only act when they are links" | True for buttons/lists, but **commerce payloads** (catalog, carousel, payment, single-select) are dropped entirely, not shown as labels | **IMPRECISE** | `evolution/model.rs:486-504` |
| D9 | `:116-117` | "Albums appear as separate photos, not in a grid" | Correct in effect; the mechanism (opener parsed then dropped, siblings from `associatedChildMessage`) is not described | **PARTIAL** | `evolution/model.rs:601-612`; `evolution/model.rs:777` |
| D10 | `:108` | "Animated Lottie stickers ... remain an unsupported message" | They land in the generic `kind == "sticker"` path and fail as a broken `<img>`, not as an "unsupported message" | **IMPRECISE** | `Conversation.svelte:616-620,1213-1215` |
| D11 | `:109` | "comments, hidden messages ... remain an unsupported message" | No `system`/`protocol` kind exists, so these cannot be singled out; they show the generic unsupported pill | **IMPRECISE** | `format.ts:22`; `Conversation.svelte:658-662` |
| D12 | `:112-113` | "only one's own messages can be deleted or edited" | True, but there is **no "delete for me"** at all for incoming messages, and `evo_discard` exists only for failed/unknown own sends | **MISSING** | `Conversation.svelte:722-726`; `commands/evolution.rs:817-838` |
| D13 | `:113` | "failed media sends have no send again" | True and understated: `evo_discard` is the *only* recovery, and media timeouts surface as `Unknown`, not `Failed` | **PARTIAL** | `commands/evolution.rs:539-544`; `client.rs:446-451` |
| D14 | `:125-127` | "Zoom, customizations, spell checker, and the built-in account switcher apply only to WhatsApp Web" | Correct, but omits **proxy**, **audio mute**, **PDF click**, **deep links**, **`Ctrl+M` with a message**, and **drafts** | **MISSING** | `client.rs:359-366`; `lifecycle.rs:120-135` |
| D15 | `:127` | "'send message to a number' opens WhatsApp Web" | `open_chat_by_number` handles Evo when the message is empty | **OUTDATED** | `commands/webview.rs:85-96` |
| D16 | `:107-110` | Layout parity list ("search, All/Unread/Groups, Archived folder") | Accurate, no mention that Archive is read-only and up to 5 min stale (mentioned only later at `:111-112`) | **OK** | `ChatView.svelte:294-305`; `mod.rs:47` |
| D17 | `:110-111` | "not the status sidebar, channels and calls, or audio recording" | Confirmed; add **group creation/admin**, **message search**, **starred/pins** | **MISSING** | no `MediaRecorder`; `ChatView.svelte:26` |
| D18 | `:40` | "Evolution Go chat media follow the same flow and history" | `save_native` bypasses `multiple_download_permission`; no prompt dialog | **IMPRECISE** | `downloads/mod.rs:304,387-427`; `Conversation.svelte:423,653` |
| D19 | `:43` | "both mappings must stay identical" | `Ctrl+Shift+V` (`paste_plain_text`) exists only in the page, not in `shortcuts.ts` (documented in AGENTS.md, not here) | **PARTIAL** | `src/lib/shell/shortcuts.ts:8-50`; `shortcuts.test.ts:66-69` |
| D20 | `:52-129` | No mention anywhere of **drafts not persisting**, **no logout**, **no proxy for Evo**, **no zoom for Evo** | All four are Major rows in §1 | **MISSING** | §1.3-1.5 |

> Note: `docs/parity.md` is 129 lines total, so the brief's "lines 52-129"
> range covers the table tail plus the whole "Known gaps" section.

---

## 3. Bugs found during audit

| # | Bug | file:line | Repro hint |
|---|---|---|---|
| B1 | `send_media` maps `connect` errors to `Network` and everything else to `Ambiguous`, but — unlike `send_call` — never treats server `502/504` as `Ambiguous`; a gateway timeout on upload is stored as `Failed` and shown as "not sent" although it may have been delivered | `src-tauri/src/evolution/client.rs:436-452` (`send_call`), `:623-633` (`send_media` -> `Self::finish`) | Put a proxy in front of the Evolution server that answers `/send/media` with 504; the message shows `failed` |
| B2 | `evo_retry` rejects anything but `MessageKind::Text`, so failed images/videos/docs can only be discarded | `src-tauri/src/commands/evolution.rs:539-544` | Send an image with the server stopped; the only menu item is "Remove" |
| B3 | `edit` reads `editedMessage.body` without checking the target was not revoked, and never updates `raw`, so an edited media caption cannot be re-downloaded afterwards | `evolution/model.rs:740-752` | Edit a photo caption; clear the media cache; the photo no longer loads |
| B4 | `pending_message` writes `raw: {"conversation": body}` for media too; if `confirm_sent` lands before the `SendMessage` echo, `!inserted` keeps that bogus `raw`, breaking re-download after cache loss | `src-tauri/src/commands/evolution.rs:441`; `evolution/store.rs:1515-1522` (HEAD: `:1421-1428`) | Send a slow image, kill the cache dir, reopen the chat |
| B5 | `evo_set_open_chat` does not `canonical()` the chat, so an unmerged LID chat still notifies while it is open (compare `evo_mark_read`) | `src-tauri/src/commands/evolution.rs:340-347` | Receive a message on a LID chat while it is open; notification appears |
| B6 | `ContextMenu` offers "Sync profile photo" for Evolution Go accounts (no kind gate), unlike the edit dialog | `src/lib/accounts/contextMenu.ts:15-19` | Right-click an Evolution Go account card -> "Sync profile photo" errors |
| B7 | "Advanced options / User-Agent" is shown for Evolution Go accounts, and the dialog announces a "User-Agent changed" restart that changes nothing | `src/lib/accounts/AccountEditDialog.svelte:186-200` | Edit an Evolution Go account; change the User-Agent; restart notice appears |
| B8 | Dropped files skip both the 100 MB check and the image thumbnail that pasted files get | `src/lib/evolution/Conversation.svelte:106-111` vs `:362-379`; `src/lib/evolution/paste.ts:2,22-30` | Drag a 200 MB video onto the composer: queued without warning; paste the same file: rejected |
| B9 | `class:own={r.mine}` on reactions has no CSS rule anywhere, so "my reaction" is visually indistinguishable | `src/lib/evolution/Conversation.svelte:693` | React to a message; nothing highlights |
| B10 | Reaction count sums all emoji into one number instead of per-emoji counts | `src/lib/evolution/Conversation.svelte:694` | React 👍 twice and ❤️ once: one bubble shows "👍❤️ 3" |
| B11 | `Ctrl+N` (`new_chat`) is dispatched only to the `wa-*` webview (`eval_on(target, ...)`); with an Evolution Go account active it does nothing, and `onUiAction` has no `new_chat` branch | `src-tauri/src/app/actions.rs:107-111`; `src/routes/+page.svelte:175-201` | Focus an Evolution Go account, press `Ctrl+N` |
| B12 | `evolution.logout` (`evo_logout`) is exposed in IPC and capabilities but called from nowhere, so an Evolution Go session cannot be unlinked from the app | `src/lib/ipc/index.ts:157`; `capabilities/default.json:91` | Search for `logout(` in `src/` -> no callers |
| B13 | `theme_fallback()` is dead code: a failed ThemeController only logs, leaving WhatsApp's own theme | `src-tauri/src/webview/scripts.rs:133-138`; `commands/bridge.rs:102-107` | Force `findThemeContext` to fail; the page keeps WA's theme |
| B14 | `bridge.js` shortcut handler lacks the `e.repeat` guard that `+page.svelte` has, so holding a key re-fires the action | `webview/scripts/bridge.js:180-191` vs `src/routes/+page.svelte:227` | Hold `F5` on a WhatsApp Web account |
| B15 | `Client::new` never receives `settings.proxy`, so Evolution Go traffic (REST + WS) bypasses the configured proxy while the UI implies it is tunneled | `client.rs:359-366`; `proxy.rs` | Enable a proxy in Privacy & Network, watch Evo traffic leave directly |
| B16 | `Event::Presence` is parsed and thrown away although `PRESENCE` is subscribed | `evolution/mod.rs:919`; `client.rs:26-38` | Subscribe; presence changes never reach the UI (no online dot) |
| B17 | Journal `404` permanently disables recovery for the session (no retry), so a transient 404 loses events for the process lifetime | `evolution/mod.rs:725-728` | Front the server with something returning 404 once; the journal stays off |

### Auditor claims not reproduced

| Claim (source) | Verdict | Why |
|---|---|---|
| "albumMessage is dropped in `parse_body` (`return None`)" (#6) | **REFUTED at HEAD** | `content()` returns `Content{album: true}` (`evolution/model.rs:601-612`) and `parse` drops the opener deliberately at `:777`; siblings arrive via `associatedChildMessage`. The real gap is the **missing grouping id on `ChatMessage`**, not a dropped parse |
| "store schema v9 / `SCHEMA` v9" (#6) | **OUTDATED** | HEAD is v9 (`store.rs:308`); the dirty tree has v10 + `poll_votes` |
| "`messages()` paging can duplicate at a `ts` boundary" (#11) | **REFUTED** | tuple comparison, `store.rs:766-767` |
| "`MessageKind` has no system/protocol variant" (#5, #15) | **UNVERIFIED as a permanent gap** | true at HEAD, but the in-flight worktree change adds `Event`/`Invite` (`model.rs` *(worktree)*), which partially closes it; the TS bindings are **not** regenerated, so `src/lib/ipc/generated/MessageKind.ts` is stale the moment it lands |

---

## 4. Recommended roadmap (Major / Blocked rows only, by user impact)

1. **Apply the proxy to Evolution Go** — `Client::new` + `ws.rs` must use `settings.proxy`; settings UI must say so. [backend]
2. **Wire `evo_logout` into the account menu / connection screen** — an account cannot be unlinked today. [frontend]
3. **Draft persistence per chat** — survive chat/account switch and restart (Rust-owned, per the architecture rules). [both]
4. **View-once + disappearing**: at minimum keep the flags and refuse to re-open view-once media; ideally auto-expire. [backend]
5. **Chat management commands**: archive/pin/mute/mark-unread/delete-chat (server + local mirror) instead of the read-only Archived folder. [both]
6. **Retry for failed media** (`evo_retry` beyond `Text`) and fix the `send_media` 502/504 ambiguity (B1). [backend]
7. **Mentions, forwarded badge and system/protocol banners**: parse `contextInfo` + remaining `protocolMessage` types into real kinds. [backend]
8. **Polls**: handling `pollUpdateMessage` so votes stop arriving as unsupported messages (voting itself may stay phone-side). [backend]
9. **Zoom, spellcheck, shortcuts (`F5`, `Ctrl+N`, `Escape`, `Ctrl+Shift+V`) and deep links for Evolution Go**, or disable them honestly in the UI. [both]
10. **Composer parity basics**: voice recording, sticker/GIF send, `@` autocomplete. [both]
11. **Notification truthfulness**: contact avatar, withdraw on read, click-to-open outside Linux. [backend]
12. **Docs**: rewrite the Evo paragraph and `docs/parity.md:19,58` per §2 (D1, D2, D3, D15 first — they are simply wrong). [docs]
