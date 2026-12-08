# Changelog

## 0.1.0 — In development

### Added

- `PARITY.md` documenting the WhatsApp Web vs Evolution Go parity matrix,
  `docs/parity.md` drift, and audit bugs at commit `9323fe2`.
- Evolution Go conversations draw locations, contacts, polls, events and
  group invitations as cards, as WhatsApp Web does, instead of a one-line
  label: a location shows the sender's map picture (kept with the message),
  its name and address and opens the place in the browser's map, a live
  location is labelled as such; a contact card lists the names, organization
  and numbers of its vCards, with "Message" (opens the chat in FastZap) and
  "Copy number", and "View all" past three contacts; an event shows its
  date, place, description and call link; `ChatMessage.details`
  (`MessageDetails`) carries what each card shows, read from the stored
  proto. New message kinds `event` and `invite`.
- Evolution Go polls show the votes and take ours: each option has its count
  and bar, "View votes" lists who chose what, and clicking an option votes or
  takes the vote back (`evo_poll_vote`, `POST /message/pollvote`). Votes are
  read from the server (`GET /polls/{id}/results`) when someone votes and
  when a poll is shown (`evo_poll_refresh`), and kept in `poll_votes`.
- Evolution Go's attach button opens a menu with "Attach file", "Contact"
  and "Poll": contacts of the phone's address book are picked from a
  searchable list and sent one per message (`evo_contacts`,
  `evo_send_contact`), and a poll is written with its question, up to 12
  options and whether several may be chosen (`evo_send_poll`).
- Quick reply buttons and list rows of Evolution Go business messages answer
  the message when clicked, as tapping them on the phone does
  (`evo_button_reply`, `POST /message/buttonreply`); `MessageButton.reply`
  carries the id that answers each one.
- Evolution Go messages show WhatsApp's text formatting (`*bold*`,
  `_italic_`, `~strike~`, `` `code` `` and ``` blocks), link `www.`
  addresses, name the people a text mentions with `@`, and carry the
  "Forwarded" or "Forwarded many times" label (`ChatMessage.forwarded` and
  `mentions`, kept in the store from schema 11).
- Evolution Go business lists show their section titles and row
  descriptions, and a copy-code button copies its code instead of showing it
  in the label (`MessageButton.section`, `description`, `copy`).
- "Send again" works for Evolution Go files, contacts and polls that failed
  to send or were never confirmed, not only for text: a file is sent from
  the copy kept as its media cache (`evo_retry`).
- An Evolution Go chat keeps what was typed and not sent while the app runs:
  switching chats or accounts no longer clears the composer.
- "Unlink WhatsApp" in the Evolution Go chat list menu logs the number out
  of the instance after a confirmation (`evo_logout` had no caller); the
  stored chats are kept.
- `whatsapp:` and `wa.me` links to a phone number open that chat in the
  active Evolution Go account, or in the first one when there is no WhatsApp
  Web account, with the link's message in the composer; "chat by number"
  (`Ctrl+M`) with a message does the same instead of failing.
- On an Evolution Go account, `Ctrl+N` opens the new chat field, `Escape`
  closes the open chat, and the zoom shortcuts and the account's zoom scale
  the native chat.
- Evolution Go notifications of a chat are withdrawn when the chat is read
  (Linux).
- The app-wide mute silences the voice messages and videos played in the
  Evolution Go native chat.
- WhatsApp Web is optional: "Use WhatsApp Web" in Settings → Accounts
  (`system.whatsapp_web_enabled`, on by default) turns the mode off. Its
  accounts stay saved with their sessions but are hidden and never loaded,
  they stop counting towards the account limit, "New account" opens the
  Evolution Go setup, and the settings pages that only configure WhatsApp Web
  (Permissions, Privacy and Network, Advanced Customizations) are hidden.
- The first-run setup has an "Accounts" step to choose whether WhatsApp Web
  is used, and no WhatsApp Web page is loaded before that setup ends.
- Brazilian Portuguese translations for the new account, chat, dictionary and
  About messages.
- Evolution Go messages that failed to send, or whose send is unknown, can be
  removed from the conversation with their cached media (`evo_discard`);
  failed media sends had no way to leave the chat or free their file.
- The Brazilian Portuguese catalog is complete: every interface string used
  by the Svelte frontend and by the native Rust surfaces has a translation,
  the fuzzy and empty entries inherited from ZapZap are fixed, and strings
  the panel, title bar and close dialog rendered directly now go through
  `t()` as well; Evolution Go connection reasons, error messages returned by
  native commands, report review labels and the native image picker are
  translated too.
- `pnpm i18n:coverage [po/code.po]` reports strings used by the code that
  are missing from a catalog and exits nonzero, so a locale can be checked
  in CI; besides `t()`/`tn()`/`tr()` calls, it reads Svelte text nodes
  and attributes, literal lookup tables, static Rust error messages and
  error strings returned by Rust commands.
- The Evolution Go chat list previews audios by their duration (🎤 0:17).
- Evolution Go voice messages play in a WhatsApp-style player: play/pause,
  a waveform to click or drag for seeking, elapsed time, the sender's photo
  with a microphone badge, 1×/1.5×/2× speed while playing, one audio at a
  time, and the next consecutive audio starting on its own.
- An empty JID asks `evo_avatar` for the account's own profile photo.
- Evolution Go stores keep the duration, waveform and voice message flag of
  audios (schema version 6 fills them from the stored messages), and chat
  summaries carry the duration of an audio preview.
- Paste a copied image or file into an Evolution Go conversation with
  `Ctrl+V`, as in WhatsApp Web: it joins the attachment queue with a
  thumbnail and goes out on Send, with the draft as its caption
  (`evo_send_pasted`). A paste that also carries text stays a text paste.
- Drag files into Evolution Go conversations to stage multiple attachments,
  remove individual files and confirm sending with an optional caption.
  Uploads reject non-regular files and files larger than 100 MB.
- WhatsApp Web receives file drops for its attachment preview.
- `make install` builds the current working tree and updates the local Arch
  Linux installation through pacman, with a timestamped local package and
  unprivileged compilation, without publishing commits or touching user data.
- Tauri v2 + SvelteKit project scaffold, GPL-3.0 license, maintenance guide,
  commit convention, architecture, parity and testing documentation.
- Quality workflow running Rust formatting, clippy, tests, `svelte-check` and
  Vitest.
- Typed settings domains mirroring ZapZap's names and defaults, stored in a
  versioned `settings.json` with atomic writes and JSON merge-patch updates.
- System keyring storage for secrets (proxy password, Evolution Go keys).
- SQLite account store with WhatsApp Web and Evolution Go account kinds,
  per-account User-Agent, zoom, notifications and ordering.
- One-shot import of an existing ZapZap installation (native or Flatpak):
  `ZapZap.conf` preferences including legacy keys, accounts from `zapzap.db`,
  customization files and the proxy password.
- TypeScript bindings generated from Rust types with ts-rs.
- WhatsApp Web shell: one isolated child webview per enabled account with
  per-account User-Agent, zoom and storage, navigation allowlist, external
  links in the system browser, grid view and active-account switching.
- Injected bridge for unread counts from the page title, app shortcuts inside
  WhatsApp Web, plain-text paste (including spreadsheet tables), theme
  controller, account selector, profile photo sync and the ported ZapZap
  page scripts (Ctrl+arrow fix, PDF click, resizable chat list, WebRTC shield).
- Open chat by number and `whatsapp:`/wa.me deep link helpers.
- Command ACL: local UI and WhatsApp Web capabilities with an explicit
  per-command allowlist.
- Linux overlay stage so child webviews can be positioned under Wayland.
- Minimal Svelte shell: account sidebar with avatars, unread badges and
  do-not-disturb marker, grid and settings buttons.
- System tray with ZapZap's three icon themes and red unread counter, the
  Show/Accounts/monitoring panel/Mute/Settings/Support/Quit menu, launcher
  badge, and audio muting of WhatsApp Web pages (Linux).
- Native notifications for WhatsApp Web messages: XDG portal in Flatpak,
  `org.freedesktop.Notifications` elsewhere on Linux and the system
  notification center on Windows/macOS, with ZapZap's privacy options, per
  account do-not-disturb, silent mode, circular sender photos, tag
  replacement, closing when read and click-to-open-chat with activation
  tokens.
- Window lifecycle: closing hides FastZap to the tray unless quit on close is
  set, an optional confirmation with "Don't ask again" also guards Quit, the
  window starts hidden with start in background or --hideStart once setup is
  done, and its size, position and maximized state are restored.
- Command-line options --setSettings KEY VALUE (ZapZap key names), --wayland
  and --hideStart, plus the display backend preference applied through
  GDK_BACKEND.
- A second launch forwards its arguments: settings are applied,
  fastzap://restart restarts the app and the first whatsapp:/wa.me link opens
  in the active account; links passed at startup open once the page loads.
  SIGTERM and SIGINT quit normally and remove shown notifications.
- Flatpak builds own the application ID on D-Bus and implement
  org.freedesktop.Application, so the desktop activates the running instance,
  opens whatsapp: links and passes the focus token.
- Start with the system: the Background portal in Flatpak, an XDG autostart
  entry on other Linux installs and tauri-plugin-autostart on Windows and
  macOS, always with --hideStart.
- Auto theme follows the XDG Settings portal color-scheme and its changes,
  falling back to the toolkit theme.
- Client-side title bar with ZapZap's button themes (default, Adwaita, Plasma,
  iOS, Windows), button side and visibility, drag, double-click maximize and
  resize edges.
- Quick access panel window with accounts, unread counts, new account, mute,
  downloads and settings, following the always, when hidden and on demand
  modes, staying on top and remembering or locking its position.
- Interface translations imported from ZapZap's po/ catalogs, with live
  language switching in the UI.
- Settings window with ZapZap's pages (appearance, notifications, permissions,
  system and startup, language and downloads, network and privacy,
  performance, about), a restart bar for startup-only options, restore
  defaults and proxy password storage in the keyring.
- Optional menu bar with ZapZap's File, View, Chat, Users and Help menus as
  native popups, and Ctrl+Shift+I to open the web inspector of the active
  account.
- Interface scale applied to the shell and to every account zoom; WebKitGTK
  hardware acceleration, smooth scrolling and disable animations performance
  options.
- Accounts settings page with ZapZap's account cards (enable/disable, do not
  disturb, remove with confirmation), the edit dialog (name, generated or
  photo icon, profile photo sync, User-Agent) and the sidebar account context
  menu; New account (Ctrl+U) creates an unnamed account with a generated icon.
- Downloads following ZapZap's rules: Download dialog (Save, Open, Save as,
  Open folder, Cancel), automatic and ask every time behaviors, the multiple-
  download question with Allow once/Always allow/Block, ZapZap's file name
  sanitizing with a Chromium-style ' (N)' suffix for taken names, per-account
  Save As folder memory, auto-open of PDFs and images whose content matches
  the extension, and a history of 100 files.
- Downloads view (Ctrl+J, sidebar button, floating panel) with open, show in
  folder, delete file, remove from history and clear history, plus a busy
  indicator and a ✓ badge when a file is saved.
- Web permission requests on Linux follow ZapZap: notifications are always
  granted, features set to auto grant are allowed, anything else asks
  "Permission request" with No as the default, and a Yes is remembered for
  that account's page until it is recreated.
- Advanced customizations with ZapZap's folders and rules: global CSS/JS plus
  per-account files when the account does not inherit, @-moz-document
  userstyles filtered to WhatsApp Web, injection after every page load, and a
  settings page to create, edit, import (file or HTTPS URL up to 2 MB),
  duplicate, delete, enable and preview files; CSS changes refresh open pages.
- Spell checker on Linux with Hunspell dictionaries through Enchant: a catalog
  pinned to a wooorm/dictionaries commit with git blob SHA-1 verification,
  one-time install for the system locale, the language picker (up to 10
  languages, 4 recent), the dictionary manager with install, removal and .dic
  import, and system dictionaries listed read-only.
- Page context menu on Linux without navigation, link-opening and inspector
  entries, with Check Spelling and Languages… items.
- scripts/hunspell-catalog.mjs regenerates the embedded Hunspell catalog from
  a wooorm/dictionaries commit.
- Problem reports kept on the device: the Report a problem settings page, a
  form with a sanitized review, Markdown copied to the clipboard and the
  GitHub new-issue page, local records (20 files, 30 days), unclean-exit
  detection through a session marker, panic capture and the startup review
  prompt when failure notifications are on.
- Reset settings in the Report a problem page's maintenance section.
- Release check for official DEB, macOS and Windows builds: one GitHub request
  per process, a sidebar button with the update dialog and a row on the About
  page.
- Send message to number dialog (Ctrl+M) with country code picker, live
  validation matching the backend rules and an optional message.
- Keyboard shortcuts dialog listing the WhatsApp Web and FastZap shortcuts.
- First-run setup with six steps (basics, notifications, background, files,
  permissions, finish); Skip only marks it completed and Finish saves every
  choice, forcing Quit on close without a tray icon.
- Evolution Go REST client with separate admin and instance scopes, merged
  connect configuration, sanitized errors and ambiguous-send detection.
- Evolution Go event parser for messages, replies, media, reactions, edits,
  revokes, receipts, typing, history sync and connection events.
- Per-account SQLite chat store for Evolution Go accounts with deduplication,
  outbox states, receipts, reactions, edits, revokes, journal cursor and
  history-sync anchors.
- Evolution Go WebSocket loop with 20-second pings, bounded reconnect backoff,
  double-decoded frames, instance filtering and instance-token redaction.
- Evolution Go session manager: instance connect with preserved configuration,
  WebSocket events, journal catch-up from a saved cursor, unread counts,
  native notifications and notification clicks that open the chat.
- Evolution Go commands: account setup with keyring secrets (existing or new
  instance), pairing by QR or phone code, chats and paged messages, text and
  file sending through a local outbox, retry of failed sends, reactions,
  edits, deletes, read receipts, typing, cached media, older history requests,
  avatars and contacts.
- Typed IPC wrappers and formatting helpers for the Evolution Go chat.
- Evolution Go account setup dialog in Settings → Accounts: server address,
  admin key, instance listing, reuse or creation of an instance, and
  reconfiguration of existing accounts.
- Native Evolution Go chat in place of the webview: pairing by QR, phone code
  or passkey; connection state; chat list with avatars, search, unread counts
  and new chats by number; conversations with day separators, older pages,
  phone history requests, media, replies, reactions, edits, deletes, retries,
  receipts and typing; notification clicks open the chat.
- Linux packaging metadata: deb/rpm desktop entry template (whatsapp: and
  fastzap: links), an app-ID .desktop file and AppStream metainfo in
  packaging/share, and bundle metadata (publisher, license, descriptions,
  NSIS/WiX languages, ad-hoc macOS signing) in tauri.conf.json.
- packaging/common/build-info.sh marks official builds (FASTZAP_BUILD_* for
  build_info) and version.sh prints the version and checks that package.json,
  Cargo.toml and tauri.conf.json agree.
- Snap recipe (core24, gnome extension, WebKitGTK layout, D-Bus slot for the
  single-instance name, Secret Service plug) in packaging/snap, copied to
  snap/ by prepare.sh.
- Flatpak manifest `packaging/flatpak/io.github.quantmind_br.fastzap.yml` on
  the GNOME 50 runtime (WebKitGTK 4.1) with the rust-stable and node24
  extensions, and libayatana-appindicator from the flathub shared-modules
  submodule.
- Build workflows for deb, rpm, AppImage, Flatpak, snap, Windows (NSIS/MSI
  x86_64, NSIS arm64) and macOS (universal dmg), sharing the `setup-build`
  composite action.
- Release workflows: `release-candidate` tags and builds a release candidate,
  `release-deploy` builds every format and publishes the GitHub release.
- The quality workflow validates packaging: version consistency, desktop
  entries, AppStream metadata and shell scripts.
- Evolution Go chats archived on the phone are shown in an Archived folder
  (read from GET /chat/settings every 5 minutes and on reconnect) and no
  longer count as unread.
- Evolution Go chat summaries carry the delivery status of our newest message
  and flag the chat with yourself; receipts refresh the chat list.
- Appearance option "Show title bar" hides the window title bar, native or
  custom.
- Upgrade tests open Evolution Go stores built from the schemas released in
  0.1.0-rc.1 (version 1) and 0.1.0-rc.2/rc.3 (version 2), copied verbatim
  from each tag.
- Tests check that the account page and local shortcut maps agree and that
  every account page shortcut is an action pages may trigger.

### Fixed

- An Evolution Go upload that a reverse proxy answered with 502 or 504 is
  kept as "may have been sent" instead of failed, as text sends already
  were.
- The outbox copy of a sent Evolution Go file takes the media proto the
  server echoes, so the file can be downloaded again after its cached copy
  is gone.
- An edit that arrives after its Evolution Go message was deleted no longer
  puts text back into the deleted message.
- An Evolution Go reaction of ours is highlighted, and choosing it again
  takes it back; the tick's tooltip names the delivery state instead of
  showing its internal name.
- "Sync profile photo" and the User-Agent option are no longer offered for
  Evolution Go accounts, which have no page to read a photo from or to
  identify to.
- A vote in an Evolution Go poll, and an answer to an event's invitation, no
  longer appear in the chat as an "Unsupported message", raise its unread
  count or notify. Stores migrate to schema 10, which removes the ones
  already stored, turns stored events, invitations and newer polls
  (`pollCreationMessageV4` to `V6`) into their cards, and reads the buttons of
  stored business messages again.
- Evolution Go messages a contact sends through a broadcast list appear in
  the chat with that contact instead of a separate chat titled with the
  list's number (`+1792318046`), where a reply would go to the list. Stores
  migrate to schema 9, which moves the stored messages to the sender's chat
  and removes the list chats; our own sends to a list are not kept.
- `release-upload.sh` refuses release candidate tags whose number is not a
  positive integer, such as `-rc.1x`.
- The Arch package keeps an existing 256x256 icon folder instead of failing
  to move `256x256@2` onto it.
- The desktop entries no longer repeat the application name in `Keywords`,
  which `desktop-file-validate` warned about.
- The release candidate workflow compares an annotated tag's commit, not the
  tag object, with the commit being released.
- "Link again" on an Evolution Go account no longer shows an error when the
  restarted client has no QR code yet; the code arrives over the event stream.
- Evolution Go chats show a contact's new photo when it changes, and contact
  and group names are loaded again after a failed attempt instead of never.
- The Ctrl+Arrow word navigation fix also works on an empty editor line and
  leaves Ctrl+Alt and Ctrl+Meta arrow combinations to the page.
- WhatsApp Web notifications no longer pile up in the page: a notification
  replaces the previous one with its tag, and only the 100 newest are kept.
- Pasting plain text into an email or number field in WhatsApp Web inserts
  it instead of throwing, as those fields have no selection API.
- Glyph-only buttons in the sidebar, the downloads list and the About page
  have accessible names, and download row actions show on keyboard focus.
- The file editor saves with Cmd+S on macOS and ignores Ctrl+Alt+S and
  Ctrl+Shift+S.
- The Users menu no longer starts with a separator when no account is
  enabled, and the Chat menu reads "By phone number" in every catalog.
- Customization messages fill their `{}` placeholders in order, so an account
  or file name containing `{}` or `$&` is shown as it is.
- Settings pages follow a live language change: the Performance page's
  "not available" note and the About subtitle, which now names the running
  platform instead of always Linux. Copying text to the clipboard logs a
  failure instead of throwing, and the spell checker section waits for its
  state instead of flashing Hunspell controls on other platforms.
- The main window logs startup requests that fail instead of leaving
  unhandled rejections, and clears the saved-download badge timer on close.
- The system language follows gettext's order: the first `LANGUAGE` entry
  wins over `LC_ALL`, `LC_MESSAGES` and `LANG` (unless the locale is `C`),
  and locale modifiers such as `@latin` are dropped.
- A download saved over an existing file on another filesystem is copied to
  a hidden `.part` file first, so a failed copy leaves neither a partial file
  nor a truncated original.
- The unread count reads the first number of a WhatsApp Web title instead of
  joining every digit in it, and the total saturates instead of overflowing.
- A group key share that carries message context info no longer shows up as
  an unsupported Evolution Go message.
- Evolution Go media cache files are written to a temporary name and then
  renamed, so a concurrent save or a crash never leaves a truncated file.
- Spell checker languages and recent languages lose repeated entries even
  when they are not adjacent, and `spell_set_languages` refuses tags that are
  not dictionary names.
- Answering Always allow or Block to the multiple downloads question also
  decides the downloads already waiting, which no longer ask again; the
  question is asked for one download at a time.
- WhatsApp's own theme option is hidden with a style rule instead of being
  removed from the page under React, which could break WhatsApp's settings
  when they close, and a reinjected theme controller stops the old one's
  observers.
- Userstyles keep their WhatsApp blocks when a comment or string holds a
  brace (`content: "}"`) or the at-rule is written in another case
  (`@-MOZ-DOCUMENT`), instead of being cut short or rejected.
- Links opened at startup wait for WhatsApp's chat list before being clicked,
  instead of navigating the page (which is refused), and scripts queued for
  a page wait again while it reloads; scripts queued for a removed or
  disabled account are dropped.
- Switching accounts focuses what is shown: the local UI while a dialog or
  the grid covers the accounts, or when the account is an Evolution Go one,
  instead of a hidden WhatsApp page.
- The integrated account selector opens below its button when the interface
  scale is not 100 %, and ignores a malformed button position.
- The keyboard shortcuts dialog lists Keyboard shortcuts (`Ctrl+/`), New
  chat (`Ctrl+N`), account switching (`Ctrl+1`…`9`) and Paste as plain text
  (`Ctrl+Shift+V`).
- Settings selects show the stored value after it changes elsewhere (theme
  shortcuts, a reset), even once the user has picked from them.
- The notification privacy presets and the download dialog's More menu
  close on a click outside or on Escape, which no longer closes Settings or
  cancels the download underneath.
- Adding an account or switching Do not disturb in Settings shows an alert
  when it fails, and the spell checker language picker stays open with the
  error when the languages cannot be applied instead of closing first.
- The problem report form shows why a review could not be built instead of
  doing nothing, and ignores clicks while it is being built.
- The proxy page follows settings changed elsewhere (such as a reset) while
  its draft is untouched, and after Apply it shows the saved values, so a
  strict proxy dropped for a proxy kind without support no longer leaves
  unsaved changes behind; Restore defaults reports failures.
- Sync profile photo in the account dialog no longer stays disabled for good:
  it re-enables after an unchanged photo, an error, or 15 s without an
  answer (reporting that no photo is available), and it is hidden for
  Evolution Go accounts, which have no page to read it from.
- Open downloads folder works while settings are still loading, and the
  download history no longer throws when listing fails.
- A permission or download question whose answer fails to reach the backend
  now closes, instead of staying open and holding back every queued question
  after it; a second click no longer answers twice. The permission answer
  goes through a `permissions` wrapper in `$lib/ipc`.
- Advanced customizations show the backend's error text instead of
  `[object Object]`, report failures to save, reload, toggle or open files
  instead of failing silently, keep the scope when saving it fails, and no
  longer show a file list or preview from a scope or tab left meanwhile.
- Report and error text sanitizing removes `ws://`/`wss://` URL queries and
  bare hex keys of 32 or more digits, a failed Evolution Go send no longer
  quotes the request URL, and report files are only readable by their owner.
- The Evolution Go chat list no longer reloads on every journal poll that
  only repeats events already stored; it reloads when a push name actually
  changes.
- An Evolution Go send answered with 502 or 504 by a reverse proxy is shown
  as possibly sent instead of failed, so sending it again warns that it may
  arrive twice.
- Older Evolution Go messages keep loading after the oldest message shown was
  confirmed under its server id or moved by a LID merge: pages now end at
  that message's time and order instead of looking it up by row.
- `whatsapp:` and wa.me links open in the first enabled WhatsApp Web account
  when the active one is an Evolution Go account, instead of waiting forever
  for a page that never loads. Open chat by number opens the chat natively in
  an Evolution Go account (without a prefilled message) and reports a
  disabled account instead of doing nothing.
- An Evolution Go server whose journal keeps failing no longer gets a new
  retry loop on every reconnection: one journal read is scheduled at a time,
  and a stopped session's pending read is dropped.
- Removing an account waits for its Evolution Go session and its webview to
  close before deleting their data, and reconfiguring an Evolution Go account
  waits for the old socket to close, so the server no longer drops the new
  one with it. A stopping session no longer waits for a pending connection.
- An Evolution Go store opened while the previous session still writes waits
  up to 5 s for its lock instead of failing, and a version 1 store whose
  upgrade stopped halfway opens again instead of failing on the existing
  `archived` column.
- Notifications that expire or are dismissed on Linux are no longer kept in
  memory until FastZap exits: the daemon's `NotificationClosed` signal drops
  them, and at most the newest 200 are tracked.
- Concurrent settings or account changes no longer leave the interface
  showing an older state or apply an older change's effects last: snapshots
  are read and sent in order, effects aim at the newest settings, account
  webviews are synced one pass at a time, and resetting settings keeps the
  ZapZap import marker in the same write.
- The quick access panel's locked position follows its saved place at
  startup instead of the window's initial corner, and Reset position no
  longer snaps a hidden panel back to its old place when it shows: both
  use the position last requested until the window reports it.
- Switching the display backend back to automatic takes effect after the
  restart FastZap offers: the restarted process no longer inherits the
  `GDK_BACKEND` value exported for the previous run.
- The close confirmation and the crash report question show above settings,
  downloads and other dialogs; Escape on the close confirmation no longer
  also closes the panel behind it, and app shortcuts wait while a dialog is
  open.
- `Ctrl++` zooms in on keyboard layouts where `+` needs Shift (US, UK), in
  the account pages and in FastZap's own interface.
- The menu shows the Zoom in and Keyboard shortcuts accelerators again
  (`Ctrl+=` and `Ctrl+/`); the native menu dropped `Ctrl++` and `Ctrl+?`.
- A WhatsApp Web account in the background can no longer trigger shortcuts
  or read the clipboard through paste as plain text on Windows and macOS:
  `wa_shortcut` only accepts the account shown in the focused window.
- WhatsApp Web popups now use the account's proxy, WebRTC shield, strict
  proxy script, engine options, mute and download handling instead of
  bypassing them, and a page can no longer open a `data:` document in a new
  window.
- Editing an Evolution Go account no longer sends the saved admin key to a
  newly typed server address: another server needs its key typed and one of
  its instances loaded, and `evo_setup` refuses the saved key for any server
  but its own. Reconfiguring writes the credentials before the account and
  restores the previous ones when either step fails, and a failed new
  account leaves no key behind in the keyring.
- Evolution Go messages that arrive in the open chat while FastZap is hidden
  are marked read when the window shows or gets focus again.
- An Evolution Go message over the 64 KiB limit keeps its draft and reply
  and shows the error, instead of clearing the composer before the backend
  refused it.
- Switching Evolution Go chats quickly no longer shows the previous chat's
  messages or leaves the scroll button stuck: a live reload no longer races
  the new chat's first page, late replies for another chat are dropped,
  load failures are shown, and the chat's media, players, emoji picker and
  scroll state are reset instead of keeping large media in memory.
- An Evolution Go chat opened from a notification no longer pulls the view
  back to it whenever a contact photo loads, and is not reopened after
  closing settings, downloads or the grid: the request is consumed once.
- Sent Evolution Go messages no longer show twice until the chat is reopened:
  live reloads replace a pending bubble once the store renames it to the
  server's id or drops it for the server's echo, and an attachment echoed
  before its confirmation keeps the local media cache instead of downloading
  it again.
- An Evolution Go chat open under a contact's LID no longer turns into an
  empty chat when the LID is merged into the phone number's chat: the view
  follows the merge (`chat_merged` event), and sends, receipts, reads and
  media requests still in flight under the LID reach the phone chat instead
  of leaving messages pending.
- Evolution Go contacts writing from several devices (`5511:12@…`,
  `11:12@lid`) keep their contact and push names, map their LID to the phone
  chat, and replies quoting a message we sent from another device show as
  ours. JIDs are stored without the device suffix, push names are stored
  under the phone JID, and stores migrate to schema 8, which strips the suffix
  from stored senders, reactions and contacts.
- Evolution Go: a contact no longer shows up twice (once by the phone
  number, once by its LID) after sending it a message. The server sends to
  the LID that WhatsApp resolves for the number and echoes the send under
  it, so the echo opened a second chat that took the delivery ticks. The
  echo of our own message now teaches the LID of the phone chat holding its
  outbox copy, live messages teach the pairs in `SenderAlt`/`RecipientAlt`,
  and merging keeps the furthest status of a message both chats held. Stores
  migrate to schema 7, which merges such chats already kept apart.
- Files dragged onto a WhatsApp Web account on Linux open its attachment
  preview again. WebKitGTK hands OS file drops to the page as a
  `text/uri-list` string with an empty `dataTransfer.files`, so WhatsApp Web
  ignored them; these webviews now keep Tauri's drag-drop handler, read the
  dropped files (100 MB each) and replay the drop in the page with real
  `File` objects and a copy effect (WebKit pins a constructed
  `DataTransfer` to `none`, which WhatsApp Web rejects). While a file is
  dragged over the page, the hover is mirrored with a placeholder file, so
  WhatsApp Web shows its drop zone before the file is released. Windows and
  macOS keep the native drop.
- Audio has sound again on Linux in WhatsApp Web and Evolution Go accounts.
  WirePlumber saved a muted page's stream volume (0%) under FastZap's
  application name and restored it on every new stream, so voice messages
  played silent while their progress moved. The web processes now start with
  `PULSE_PROP=state.restore-props=false` (appended to the user's own
  `PULSE_PROP`, unless it already sets that property).
- An Evolution Go phone that is still linked but whose server client has no
  socket (the server could not reach WhatsApp at startup and never retries)
  shows as disconnected with its chats instead of a QR code that never comes.
  Retry restarts that client through the admin force reconnect, since the
  server's reconnect route refuses disconnected clients.
- Evolution Go conversations show WhatsApp business messages (templates,
  interactive, button and list messages), polls, album photos and videos,
  answers to business buttons and round video notes instead of "Unsupported
  message": their text, header media and buttons, with web links opening in
  the browser. Stores migrate to schema 5 (`messages.buttons`) and read the
  messages kept as unsupported again; an album's opening message, which only
  announces its items, is no longer kept. Media that WhatsApp serves only
  from a static URL (its own announcements) reports that it opens on the
  phone instead of failing on the server.
- Grid view is ZapZap's account overview instead of tiled webviews: a card
  per account, including Evolution Go and disabled accounts, with icon, name
  and unread count, laid out in the configured columns. A card opens its
  account; a disabled one offers to reactivate it. Grid view no longer shows
  a blank screen when the active account is an Evolution Go account.
- Evolution Go media downloads (document click and the message menu's
  Download) follow the download settings and appear in the download history,
  instead of always opening a save dialog outside of it.
- Evolution Go images with a URL but no direct path can be opened and saved;
  bare-base64 media responses and caches missing their MIME sidecar are also
  decoded with the message MIME, and loaded images open in a lightbox with a
  Download action.
- Evolution Go image and video bubbles fit the media, as in WhatsApp Web,
  instead of stretching beside it; captions, quotes and sender names wrap at
  the media width, and tiny or extreme images are cropped to a thumbnail.
- WhatsApp Web downloads are no longer lost or deleted after an account's
  webview is recreated, when the engine reports the same completion twice.
- Download history rows show the saved file name, including the ` (N)`
  suffix added when the name was taken, instead of the original name.
- On Linux, WhatsApp Web downloads that follow a failed or cancelled one
  (blocked, for example) are no longer reported as interrupted and deleted
  until a restart: completions are observed per download instead of through
  wry's report, which kept one failure flag per account forever.
- On Linux, a WhatsApp Web page whose web process crashes or hits the memory
  limit reloads after a second, as in ZapZap, instead of staying blank until
  the account's webview is recreated.
- Account updates and creation are atomic, a JSON `null` icon clears the
  avatar, partial reorders append the omitted accounts and imported accounts
  never replace existing ones.
- An unreadable `settings.json` stops startup instead of being replaced by
  defaults.
- ZapZap import decodes QSettings values like Qt: `@@` strings, quoted and
  escaped values, quoted `@Variant` lists and QVariant maps.
- An incomplete ZapZap import is retried on the next starts (up to three
  times) without touching preferences, existing secrets are kept, native
  installs are found through the XDG directories and CSS preview mappings
  are imported.
- A second launch focuses the running instance instead of starting another
  process that would race on settings and accounts.
- Plain-text paste no longer crashes on a clipboard HTML document ending in an
  unterminated tag and decodes every HTML entity in spreadsheet cells, as
  ZapZap does.
- Profile photo sync only fetches HTTPS images from WhatsApp's CDN without
  following redirects, reads at most 5 MiB, bounds the decoded image size and
  runs at most two downloads at a time.
- WhatsApp Web pages can only trigger listed app shortcuts; plain-text paste
  is handled natively on Linux and needs a focused window elsewhere, so page
  scripts cannot read the clipboard. Shortcuts act on the account that sent
  them, also in grid view.
- Account and settings commands that create webviews run asynchronously,
  avoiding the WebView2 deadlock of synchronous commands on Windows.
- macOS builds apply the configured proxy and require macOS 14, where each
  account gets its own WebKit data store instead of sharing the default
  session.
- Strict proxy mode disables WebRTC in every frame (natively on Linux) instead
  of requesting relay-only ICE, which pages could undo and which still
  bypassed the proxy.
- Disabling an account clears its unread count from the sidebar, tray,
  launcher badge and the other accounts' selector indicators.
- Changing the proxy, WebRTC shield, strict proxy or Ctrl+arrow fix recreates
  the account webviews, since a reload kept the settings captured when they
  were created.
- WhatsApp popups to allowed hosts open in a FastZap window that keeps the
  navigation allowlist and sends other links to the system browser, instead of
  an unrestricted default webview.
- The integrated account selector opens a native menu with the other enabled
  accounts and their unread counts; clicking one switches to it. The button
  did nothing before.
- Keyboard focus moves to FastZap's own screens while they cover the accounts
  and returns to the active account afterwards; keys used to go to the hidden
  WhatsApp page.
- The window starts with the configured theme instead of the toolkit default.
- Second launches arriving before startup finished are queued instead of
  crashing, and are handled off the Windows message callback to avoid a
  WebView2 deadlock.
- Turning start with the system off through --setSettings on launch removes
  the autostart entry.
- Autostart entries escape % and refuse paths with line breaks, and quick
  toggles of start with the system can no longer finish out of order.
- Notification photos are decoded with size and memory limits, off the async
  workers and two at a time.
- A notification closed by the page while it was still being posted is
  withdrawn instead of staying on screen, notification ids no longer collide
  after a page reload, the activation token is no longer lost when D-Bus
  signals interleave, and clicks on other applications' notifications are
  ignored.
- A link forwarded while its account page finished loading is no longer lost.
- macOS opens whatsapp: links delivered as Apple events.
- A locked quick access panel keeps its new placement instead of snapping back
  to the previous anchor.
- Windows and macOS builds no longer fail clippy on Linux-only notification
  helpers.
- Windows shows the unread count as a taskbar overlay icon instead of an
  unsupported badge.
- The tray Accounts action opens the account grid, as in ZapZap, instead of an
  empty panel.
- The npm Tauri packages are pinned to the Rust crates' minor versions so
  tauri dev no longer refuses to start.
- Screen sharing requests are no longer treated as camera requests on Linux,
  and permission prompts of a recreated account page are denied instead of
  granting the new page.
- Problem reports also remove quoted and unquoted credential assignments
  (passwords, tokens, API keys, Basic/Bearer authorization).
- A failed download no longer fails another account's transfer, and concurrent
  automatic downloads with the same name get distinct suffixes instead of
  replacing each other.
- Concurrent settings writes (downloads, dictionary provisioning, the UI) are
  serialized, so none of them loses another's change or shares the temporary
  file.
- An imported dictionary shows up in the open dictionary manager right away.
- Saving, importing, duplicating or deleting a CSS file restyles the open
  pages immediately.
- Reporting a problem stops with a warning when the clipboard cannot be
  written, instead of opening GitHub with nothing to paste; the report is
  marked copied only after the copy succeeds.
- App shortcuts (Ctrl+M, Ctrl+J, Ctrl+P and the rest) also work while the
  settings, downloads or another local screen has focus.
- Evolution Go QR and phone pairing requests are refused while WhatsApp is
  linked, since the server restarts a logged-in client to issue a new QR;
  passkey ceremonies open in the system browser.
- Evolution Go: the first journal read no longer sends an empty cursor, which
  the server rejected, so recovery now starts on a fresh install.
- Evolution Go: journal pages are applied in their original order in one
  transaction, so a read receipt no longer lands before its message and the
  cursor only advances when every event was stored.
- Evolution Go: a transient journal error (HTTP 503, network, timeout) is
  retried with backoff instead of turning recovery off for the session, and a
  backlog longer than one batch keeps being read.
- Evolution Go: a late send error no longer downgrades a message the server
  already confirmed as sent, delivered or read.
- Evolution Go: an instance that is linked but disconnected from WhatsApp is
  shown as offline instead of online, and Retry asks the server to reconnect
  it.
- Evolution Go: starting and stopping sessions is serialized, and stopping a
  session cancels its work in flight, so a deleted or reconfigured account no
  longer keeps an unreachable session or connects the instance afterwards.
- Evolution Go: local chats, media and the journal cursor are tied to the
  server, instance and linked phone; pointing an account elsewhere or linking
  another phone starts from a clean store instead of mixing conversations.
- Evolution Go: the WebSocket reconnects when nothing (not even a pong)
  arrives for 65 seconds, and its writes and close are time-limited, so a
  silently dead network no longer looks online.
- Evolution Go: an open conversation is no longer reloaded (clearing the draft
  and sending another read request) every time the chat list refreshes, and an
  older page that arrives after switching chats is discarded instead of shown
  in the new chat.
- The single-instance D-Bus name stays
  io.github.quantmind_br.fastzap.SingleInstance after the bundle identifier
  change, so Flatpak still lets FastZap own it.
- Flatpak builds on the NVIDIA driver turn off WebKitGTK's DMA-BUF renderer at
  startup, which otherwise made Wayland drop the connection (Error 71) and the
  app exit; an explicit `WEBKIT_DISABLE_DMABUF_RENDERER` still wins.
- The snap recipe reads `build-info.env` line by line instead of sourcing it,
  so values with spaces (`GitHub Actions`) no longer run as commands.
- `.gitignore` anchors the snap package pattern to the repo root so Vitest
  snapshot files stay tracked, and ignores the `parts/`, `stage/` and `prime/`
  directories left by local snap builds.
- Shell scripts keep LF line endings through `.gitattributes`, so the Windows
  build runners can run `build-info.sh` and `version.sh` after a CRLF
  checkout.
- `version.sh` rejects unknown arguments and missing versions, reads the Cargo
  version from the `[package]` table only, and `--check` also compares the
  newest AppStream release.
- `build-info.sh` marks a build `Official` only on GitHub Actions runs of
  `quantforge-br/fastzap`; forks and local runs record channel `Unknown`.
- The deb/rpm desktop entry sets `StartupWMClass=fastzap` directly instead of
  reusing the bundler's `Exec` value.
- `Release Deploy` runs on `released`, so promoting a pre-release also builds
  the packages; it checks the tag against the app version first, serializes
  runs per tag and passes only the snap store secret. `Release Candidate` runs
  from `main` only, validates `rc` and the base version, refuses an existing
  tag on another commit and no longer rewrites release notes on re-runs.
- The snap workflow skips the Snap Store step when
  `SNAPCRAFT_STORE_CREDENTIALS` is not configured instead of failing the
  release.
- `@types/node` is a direct dev dependency, so `pnpm check` resolves
  `node:process` in `vite.config.js` on a clean install.
- The snap build unsets the gnome extension's `LD_LIBRARY_PATH`, which made
  the rustup snap crash on the SDK's glibc.
- The snap build installs the `packageManager` pnpm with npm, because the node
  snap ships no corepack.
- Release uploads send every file under the downloaded artifacts, so the
  Windows x64 installers in `nsis/` and `msi/` subdirectories reach the
  release.
- Register the dialog plugin; opening a file or folder picker (downloads,
  avatars, customizations, attachments, dictionaries) aborted the app.
- Evolution Go conversations no longer grow past the window after older
  messages load, which hid the composer and blocked scrolling.
- Expired Evolution Go media (WhatsApp CDN 403/404/410) shows a short notice
  in the message instead of a raw server error over the chat.
- Evolution Go delivery and read ticks now update for direct chats whose
  receipts name the contact's LID instead of the phone number; read-on-
  another-device clears those chats' unread count too.
- Evolution Go notes to yourself show as read once sent, as on the phone; the
  server drops the receipts WhatsApp sends for them.
- WhatsApp Web background frames on other hosts (e.g. flows.whatsapp.net cache
  management) are blocked instead of opening in the browser at every start, as
  in ZapZap.
- The Evolution Go composer text lines up with its buttons.
- Evolution Go chat list ticks update when a send fails, times out or is
  retried.
- Window decorations follow the appearance settings instead of being restored
  from the last session.
- Evolution Go: a chat the phone names by its LID (older messages loaded from
  the phone, archived chats) merges into the phone-number chat instead of
  showing as a second contact; stores with LID chats read the server journal
  again once to merge them, and on-demand history no longer resets unread
  counts.
- Evolution Go: typing indicators name group senders by phone number, and a
  LID listed twice in one history sync keeps the phone number from the
  explicit mapping.
- Evolution Go: new messages no longer wait for a restart when the server
  stops routing events to an open WebSocket (its cleanup of an older socket
  unregisters the newer one). The journal is read every 30 s while the socket
  is up, missed messages appear and notify, and a socket that missed them is
  replaced; a replaced socket reconnects only after the server dropped the
  old one.
- Evolution Go replies show the quoted message with its author ("You" or the
  contact) and content instead of a bare "Quoted message": replies sent from
  FastZap, quoted media without a caption (by kind, documents by name) and
  edited quotes; stores migrate to schema 4 (`messages.quote_kind`) and fill
  the kind and text of stored quotes.

### Changed

- `docs/parity.md` matches the code: the account switcher lives in
  `theme_controller.js`, `persistent_cookies` has no effect while
  `scroll_animator` and `ctrl_arrow_visual_navigation_fix` do, and the
  Evolution Go gaps are listed by area, including that its traffic does not
  use the configured proxy.
- Evolution Go poll options are part of the poll's card
  (`MessageDetails.options`) instead of `ChatMessage.buttons`, and a location
  without a name no longer uses its coordinates as the message text.
- CI downloads the actionlint 1.7.7 release archive and checks its SHA-256
  instead of running the project's download script from a mutable tag.
- `docs/maintenance.md` lists `packaging/arch/install.sh` in the shellcheck
  command, matching CI.
- The `frontend` CI job runs `pnpm i18n:coverage`, so a source string without
  a Brazilian Portuguese translation fails the build.
- The WhatsApp Web navigation allowlist only accepts its hosts over HTTPS
  and refuses `about:blank` with a fragment as well as without one.
- Svelte components read IPC rejections through the shared `errorMessage`
  helper in `$lib/ipc` instead of local copies.
- The upload size cap, file reading and MIME table live in the `upload`
  module, shared by Evolution Go attachments and WhatsApp Web drops.
- docs/parity.md declares that Windows and macOS notifications are not
  replaced, withdrawn or removed on exit.
- Account icons use ZapZap's generated SVG icon and its icon profile format,
  which keeps both the generated icon and a photo; a synced profile photo no
  longer discards the generated icon. The default account (id 1) cannot be
  removed.
- About's Report a problem row opens the report dialog instead of the issue
  list.
- The main window shows the onboarding on first run and opens the send
  message and shortcuts panels instead of placeholders; architecture and
  parity docs cover them.
- Architecture, parity and testing documentation describe the Evolution Go
  account mode, its secrets handling and its known gaps.
- Docs: architecture and testing notes describe the Evolution Go journal
  retries, store binding, lifecycle lock and WebSocket deadlines.
- Testing notes explain the blank WhatsApp Web page in sessions without a
  PipeWire server (pipewire-alsa deadlocks the web process when the page
  opens an audio sink) and how to route ALSA to a null sink there.
- App icons (Linux PNGs, Windows .ico, macOS .icns, Store logos) are generated
  from the FastZap SVG in packaging/share/icons instead of the Tauri template.
- Tauri's bundle identifier is io.github.quantmind-br.fastzap, because bundle
  identifiers cannot contain an underscore; the app ID, D-Bus name, keyring
  service and config, data and cache folders stay
  io.github.quantmind_br.fastzap. Saved window geometry starts over once.
- Windows builds are labelled "Windows x86_64" and "Windows arm64" (one build
  makes both the NSIS and MSI installers), and both keep the release check.
- pnpm is pinned through packageManager (pnpm@12.9.1) and the lockfile records
  it, so CI, Flatpak and snap builds use the same version.
- Documentation covers packaging: identifiers, bundle formats, the Flatpak and
  snap recipes, local build and validation commands, the release process and
  the installation section of the README.
- Build workflows check out the release tag, build with a read-only token and
  no persisted credential, have timeouts and pinned runner images, and attach
  assets from a separate `publish` job through `release-upload.sh`, which
  requires an existing release whose tag matches the app version; third-party
  actions are pinned by SHA, the deb job checks that its `Depends` really
  resolve, and the snap only reaches the store from a tag.
- The quality workflow pins third-party actions by SHA, bounds the packaging
  job, validates the rendered deb/rpm desktop template and lints the workflows
  with actionlint.
- AppStream metadata gains Brazilian Portuguese summary and description and
  declares the `social-info` and `social-location` content ratings.
- The official repository is `quantforge-br/fastzap` (update check, problem
  reports, About page, AppStream URLs, bundle homepage and `build-info.sh`);
  GitHub Actions is disabled on the `quantmind-br` account. The app ID
  `io.github.quantmind_br.fastzap` is unchanged.
- The Flatpak workflow pins its privileged builder container by digest.
- The Evolution Go chat replicates the WhatsApp Web layout: chat list with
  search, All/Unread/Groups filters, Archived row, ticks and media icons;
  conversation with wallpaper, day pills, tailed bubbles with in-bubble ticks,
  reaction pills, link opening, scroll-to-bottom and a rounded composer with
  emoji picker.
- AGENTS.md becomes the repository guidelines for coding assistants:
  architecture and data flow, key directories, commands, the IPC command
  checklist, Rust and Svelte conventions, generated files (including where
  ts-rs writes when cargo runs from the repository root) and testing.
- Evolution Go chat list reads the status of our newest messages in one
  indexed query.
- The quality workflow regenerates the translation catalogs and, on Linux,
  the IPC bindings and command permissions, and fails when they differ from
  the committed files; clippy and tests run with `--locked`, tests from
  `src-tauri/`.
- `make install` touches `src-tauri/build.rs`, so the build script reruns
  from this checkout even when another checkout shared its target directory.
- All project documentation is now in English: `README.md`, `AGENTS.md`,
  `docs/` and `IDEATION_UI_UX.md` are translated, internal anchors
  (`#packaging`) and the Conventional Commits URL are updated, and the
  guidelines state that docs, code, comments, `CHANGELOG.md` and commits
  are in English.

### Removed

- The unused `proxy::credentials_supported` helper.
- The unused `tauri-plugin-clipboard-manager` dependency.
- The donation page, the startup support reminder, the Support FastZap tray,
  settings and About entries, the `donation_open*` commands and the
  `notifications.donation_message_hidden` setting.
- ZapZap mentions in the About credits, the AppStream metainfo and the
  console messages of the injected WhatsApp Web scripts.
- The duplicate ts-rs bindings in `src-tauri/bindings/`, now ignored.
- The internal `lock` action and the page's `lockApp` helper, which nothing
  triggered.
