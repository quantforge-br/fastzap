<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { onMount, tick, untrack } from "svelte";

  import { t, uiLocale } from "$lib/i18n/index.svelte";
  import { errorMessage, evolution, type ChatMessage, type ChatSummary, type Contact } from "$lib/ipc";
  import { store as settingsStore } from "$lib/stores/settings.svelte";

  import Avatar from "./Avatar.svelte";
  import ContactCard from "./ContactCard.svelte";
  import ContactDialog from "./ContactDialog.svelte";
  import { draftOf, saveDraft } from "./drafts";
  import EventCard from "./EventCard.svelte";
  import {
    bubbleTime,
    dayLabel,
    kindLabel,
    mergeMessages,
    previewText,
    senderColor,
    startsDay,
    startsGroup,
    statusIcon,
    statusLabel,
    textParts,
  } from "./format";
  import Icon, { type IconName } from "./Icon.svelte";
  import LocationCard from "./LocationCard.svelte";
  import { fileBase64, MAX_UPLOAD_BYTES, pastedFiles, pastedName } from "./paste";
  import PollCard from "./PollCard.svelte";
  import PollDialog from "./PollDialog.svelte";
  import { jidNumber } from "./special";
  import VoiceMessage from "./VoiceMessage.svelte";
  import { nextAudio } from "./voice";

  let {
    accountId,
    chat,
    avatar = null,
    typing = "",
    version = 0,
    online,
    draftVersion = 0,
    onclose,
    onopenchat,
  }: {
    accountId: number;
    chat: ChatSummary;
    avatar?: string | null;
    /** Typing state reported by the contact ("composing", "recording"). */
    typing?: string;
    /** Bumped by the parent when this chat's messages changed. */
    version?: number;
    online: boolean;
    /** Bumped by the parent when it replaced this chat's stored draft. */
    draftVersion?: number;
    onclose: () => void;
    /** Open the chat with a shared contact. */
    onopenchat: (jid: string) => void;
  } = $props();

  const PAGE = 50;
  const MAX_TEXT_BYTES = 65_536;
  const QUICK_REACTIONS = ["👍", "❤️", "😂", "😮", "😢", "🙏"];
  const EMOJIS = (
    "😀 😃 😄 😁 😆 😅 😂 🤣 😊 😇 🙂 😉 😍 🥰 😘 😋 😜 🤪 😎 🤩 🥳 😏 😒 😞 😔 😢 😭 😤 😠 😡 🤯 😳 🥺 😱 🤔 🤭 🤫 🙄 😴 🤤 " +
    "😷 🤒 👍 👎 👏 🙌 🙏 💪 👋 🤝 ✌️ 🤞 👌 👀 🔥 ✨ 🎉 💯 ✅ ❌ ⭐ ❤️ 🧡 💛 💚 💙 💜 🖤 💔"
  ).split(" ");
  // An original doodle tile, drawn as a mask in the theme's doodle color.
  const DOODLE = `<svg xmlns="http://www.w3.org/2000/svg" width="240" height="240" fill="none" stroke="#000" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="30" cy="30" r="10"/><path d="M120 40c-6-10-20-6-18 4 2 8 18 18 18 18s16-10 18-18c2-10-12-14-18-4z"/><path d="m200 20 4 9 10 1-7 7 2 10-9-5-9 5 2-10-7-7 10-1z"/><rect x="20" y="110" width="36" height="24" rx="8"/><path d="m30 134-4 8 10-8"/><circle cx="114" cy="146" r="6"/><path d="M120 146v-28l14-4v8"/><path d="M170 120c6-8 12 8 18 0s12 8 18 0 12 8 18 0"/><circle cx="60" cy="200" r="4"/><circle cx="60" cy="190" r="5"/><circle cx="70" cy="200" r="5"/><circle cx="60" cy="210" r="5"/><circle cx="50" cy="200" r="5"/><rect x="150" y="180" width="40" height="28" rx="6"/><circle cx="170" cy="194" r="8"/><circle cx="100" cy="200" r="2"/><circle cx="220" cy="90" r="2"/><path d="M90 70a14 14 0 1 0 14 18 11 11 0 0 1-14-18z"/></svg>`;
  const wallpaper = `url("data:image/svg+xml,${encodeURIComponent(DOODLE)}")`;
  // Primitive, so refreshing the chat list (a new `chat` object for the same
  // JID) does not rerun the effects below.
  const chatJid = $derived(chat.jid);
  const target = $derived({ accountId, chat: chatJid });

  let messages = $state<ChatMessage[]>([]);
  let exhausted = $state(false);
  let draft = $state("");
  let replyTo = $state<ChatMessage | null>(null);
  let editing = $state<ChatMessage | null>(null);
  let menu = $state<{ id: string; kind: "actions" | "react" } | null>(null);
  let chatMenu = $state(false);
  let emojiPicker = $state(false);
  let attachMenu = $state(false);
  /** What the attach menu is writing: a poll, or the contacts to share. */
  let dialog = $state<"poll" | "contact" | null>(null);
  // One answer per click on a business button.
  let answering = $state(false);
  let media = $state<Record<string, string>>({});
  let lightbox = $state<ChatMessage | null>(null);
  let failure = $state("");
  let requestedOlder = $state(false);
  let atBottom = $state(true);
  let conversation: HTMLElement;
  let dragging = $state(false);
  /** A dropped file is sent from its `path`, a pasted one from memory. */
  type Attachment = { id: string; name: string; path?: string; file?: File; preview?: string };
  // Replaced as a whole by `setAttachments`, which frees the previews it drops.
  let attachments = $state.raw<Attachment[]>([]);
  let pasted = 0;
  let sendingFiles = $state(false);
  let disposed = false;

  function setAttachments(next: Attachment[]) {
    for (const old of attachments) {
      if (old.preview && !next.includes(old)) URL.revokeObjectURL(old.preview);
    }
    attachments = next;
  }

  const fileName = (path: string) => path.split(/[\\/]/).pop() || path;

  onMount(() => {
    const unlisten = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (disposed) return;
      if (payload.type === "leave") {
        dragging = false;
        return;
      }
      const x = payload.position.x / window.devicePixelRatio;
      const y = payload.position.y / window.devicePixelRatio;
      const hit = document.elementFromPoint(x, y);
      const accepted = online && !editing && !sendingFiles && !!hit && conversation.contains(hit);
      dragging = accepted && payload.type !== "drop";
      if (accepted && payload.type === "drop") {
        const queued = new Set(attachments.map((a) => a.path));
        const paths = [...new Set(payload.paths)].filter((path) => !queued.has(path));
        setAttachments([...attachments, ...paths.map((path) => ({ id: path, name: fileName(path), path }))]);
        composer?.focus();
      }
    });
    unlisten.catch((e) => { if (!disposed) failure = errorMessage(e); });
    // Messages that arrived while the window was hidden are read once it shows.
    const readOnReturn = () => {
      if (document.visibilityState === "visible" && chat.unread > 0) {
        evolution.markRead(target).catch(() => {});
      }
    };
    document.addEventListener("visibilitychange", readOnReturn);
    window.addEventListener("focus", readOnReturn);
    return () => {
      disposed = true;
      setAttachments([]);
      document.removeEventListener("visibilitychange", readOnReturn);
      window.removeEventListener("focus", readOnReturn);
      unlisten.then((stop) => stop()).catch(() => {});
    };
  });
  let list: HTMLElement;
  let composer: HTMLTextAreaElement;
  let typingTimer: ReturnType<typeof setTimeout> | undefined;
  let composing = false;

  function nearBottom(): boolean {
    return !list || list.scrollHeight - list.scrollTop - list.clientHeight < 120;
  }

  async function scrollToBottom() {
    await tick();
    if (list) list.scrollTop = list.scrollHeight;
  }

  // Bumped per chat shown, so a reply for another chat is dropped.
  let shown = 0;

  // A new chat: forget the previous one, load its newest page and mark it read.
  $effect(() => {
    const jid = chatJid;
    const current = ++shown;
    untrack(() => {
      messages = [];
      exhausted = false;
      replyTo = null;
      editing = null;
      draft = draftOf(accountId, jid);
      setAttachments([]);
      dragging = false;
      lightbox = null;
      failure = "";
      requestedOlder = false;
      menu = null;
      chatMenu = false;
      emojiPicker = false;
      attachMenu = false;
      dialog = null;
      polled.clear();
      atBottom = true;
      media = {};
      mediaErrors = {};
      playingId = null;
      autostartId = null;
    });
    evolution
      .messages({ accountId, chat: jid }, null, PAGE)
      .then(async (page) => {
        if (current !== shown) return;
        messages = page;
        exhausted = page.length < PAGE;
        await scrollToBottom();
      })
      .catch((e) => {
        if (current === shown) failure = errorMessage(e);
      });
    evolution.markRead({ accountId, chat: jid }).catch(() => {});
    const opened = { accountId, chat: jid };
    return () => {
      // What was typed and not sent waits for the chat to be opened again;
      // the text of an edit under way is not a draft.
      saveDraft(opened.accountId, opened.chat, editing ? "" : draft);
      stopTyping(opened);
    };
  });

  // A link or "chat by number" put a message in this chat's draft.
  $effect(() => {
    if (!draftVersion) return;
    untrack(() => {
      draft = draftOf(accountId, chatJid);
      editing = null;
      composer?.focus();
    });
  });

  // Live changes of the chat shown: reload the newest page and merge it. A
  // switch to another chat is the effect above's to load.
  let live = { jid: "", version: 0 };
  $effect(() => {
    const next = { jid: chatJid, version };
    const previous = live;
    live = next;
    if (next.jid !== previous.jid || next.version === previous.version || next.version === 0) return;
    const current = shown;
    const stick = untrack(nearBottom);
    evolution
      .messages({ accountId, chat: next.jid }, null, PAGE)
      .then(async (page) => {
        if (current !== shown) return;
        // A short page is the whole chat.
        messages = page.length < PAGE ? page : mergeMessages(messages, page, true);
        if (stick) await scrollToBottom();
        if (document.visibilityState === "visible" && page.some((m) => !m.from_me)) {
          evolution.markRead({ accountId, chat: next.jid }).catch(() => {});
        }
      })
      .catch(() => {});
  });

  let loadingOlder = false;

  async function loadOlder() {
    if (loadingOlder || exhausted || messages.length === 0) return;
    const from = target;
    const before = { ts: messages[0].ts, seq: messages[0].seq };
    const height = list.scrollHeight;
    loadingOlder = true;
    try {
      const page = await evolution.messages(from, before, PAGE);
      // The user may have switched chats meanwhile.
      if (from.chat !== chatJid || from.accountId !== accountId) return;
      exhausted = page.length < PAGE;
      messages = mergeMessages(messages, page);
      await tick();
      list.scrollTop = list.scrollHeight - height;
    } catch (e) {
      if (from.chat === chatJid) failure = errorMessage(e);
    } finally {
      loadingOlder = false;
    }
  }

  // The phone sends older messages later as a history sync.
  async function requestOlder() {
    chatMenu = false;
    failure = "";
    try {
      requestedOlder = await evolution.loadOlder(target);
    } catch (e) {
      failure = errorMessage(e);
    }
  }

  function onScroll() {
    atBottom = nearBottom();
    if (list.scrollTop < 40) loadOlder();
  }

  function stopTyping(to = target) {
    clearTimeout(typingTimer);
    if (composing) {
      composing = false;
      evolution.typing(to, false).catch(() => {});
    }
  }

  // The composer grows with its text, up to a few lines.
  function fitComposer() {
    if (!composer) return;
    composer.style.height = "auto";
    composer.style.height = `${Math.min(composer.scrollHeight, 140)}px`;
  }

  $effect(() => {
    void draft;
    tick().then(fitComposer);
  });

  function onInput() {
    if (editing || !online) return;
    if (!composing) {
      composing = true;
      evolution.typing(target, true).catch(() => {});
    }
    clearTimeout(typingTimer);
    typingTimer = setTimeout(() => stopTyping(), 4000);
  }

  async function submit() {
    if (!online || sendingFiles) return;
    if (attachments.length && !editing) {
      await sendAttachments();
      return;
    }
    const text = draft.trim();
    if (!text) return;
    // The backend's limit, checked before the draft is cleared.
    if (new TextEncoder().encode(text).length > MAX_TEXT_BYTES) {
      failure = t("The message is empty or too long.");
      return;
    }
    failure = "";
    emojiPicker = false;
    stopTyping();
    try {
      if (editing) {
        await evolution.edit(target, editing.id, text);
        editing = null;
      } else {
        const quote = replyTo?.id ?? null;
        replyTo = null;
        draft = "";
        await scrollToBottom();
        await evolution.sendText(target, text, quote);
        return;
      }
      draft = "";
    } catch (e) {
      failure = errorMessage(e);
    }
  }

  async function sendAttachments() {
    const to = target;
    const files = [...attachments];
    const caption = draft.trim();
    const quote = replyTo?.id ?? null;
    sendingFiles = true;
    failure = "";
    stopTyping();
    try {
      for (const item of files) {
        if (disposed || to !== target || !online) break;
        // An attempted upload may have reached the server: never queue it again.
        setAttachments(attachments.filter((queued) => queued !== item));
        if (item.file) await evolution.sendPasted(to, caption, quote, item.name, await fileBase64(item.file));
        else if (item.path) await evolution.sendFile(to, caption, quote, item.path);
      }
      if (!disposed && to === target && attachments.length === 0) {
        draft = "";
        replyTo = null;
      }
    } catch (e) {
      if (!disposed && to === target) failure = errorMessage(e);
    } finally {
      sendingFiles = false;
    }
  }

  function openDialog(kind: "poll" | "contact") {
    attachMenu = false;
    emojiPicker = false;
    dialog = kind;
  }

  async function sendPoll(question: string, options: string[], multiple: boolean) {
    dialog = null;
    failure = "";
    await scrollToBottom();
    try {
      await evolution.sendPoll(target, question, options, multiple);
    } catch (e) {
      failure = errorMessage(e);
    }
  }

  // The server takes one contact per message.
  async function sendContacts(contacts: Contact[]) {
    const to = target;
    const quote = replyTo?.id ?? null;
    dialog = null;
    replyTo = null;
    failure = "";
    await scrollToBottom();
    try {
      for (const [i, contact] of contacts.entries()) {
        if (disposed || to !== target) break;
        await evolution.sendContact(to, contact.name, jidNumber(contact.jid), i === 0 ? quote : null);
      }
    } catch (e) {
      if (!disposed && to === target) failure = errorMessage(e);
    }
  }

  async function vote(m: ChatMessage, options: string[]) {
    failure = "";
    try {
      await evolution.pollVote(target, m.id, options);
    } catch (e) {
      failure = errorMessage(e);
      throw e;
    }
  }

  // Votes cast while the chat was not followed are read when its poll shows,
  // once per poll and chat opened.
  const polled = new Set<string>();

  function pollVotes(node: HTMLElement, m: ChatMessage) {
    const observer = new IntersectionObserver((entries) => {
      if (!entries.some((e) => e.isIntersecting)) return;
      observer.disconnect();
      if (!online || polled.has(m.id)) return;
      polled.add(m.id);
      evolution.pollRefresh(target, m.id).catch(() => {});
    });
    observer.observe(node);
    return { destroy: () => observer.disconnect() };
  }

  // Choosing a quick reply or list row answers as tapping it on the phone.
  async function answer(m: ChatMessage, index: number) {
    if (answering) return;
    answering = true;
    try {
      await scrollToBottom();
      await act(() => evolution.buttonReply(target, m.id, index));
    } finally {
      answering = false;
    }
  }

  async function attach() {
    attachMenu = false;
    if (!online || editing || sendingFiles) return;
    const to = target;
    const caption = draft.trim();
    const quote = replyTo?.id ?? null;
    sendingFiles = true;
    failure = "";
    try {
      if (await evolution.sendFile(to, caption, quote, null) && to === target) {
        draft = "";
        replyTo = null;
      }
    } catch (e) {
      if (to === target) failure = errorMessage(e);
    } finally {
      sendingFiles = false;
    }
  }

  // Ctrl+V of a copied image or file queues it like a drop, as WhatsApp Web
  // previews it: Send confirms, with the draft as the caption.
  function onPaste(e: ClipboardEvent) {
    const files = pastedFiles(e.clipboardData);
    if (!files.length) return;
    e.preventDefault();
    if (!online || editing || sendingFiles) return;
    const fits = files.filter((file) => file.size <= MAX_UPLOAD_BYTES);
    if (fits.length < files.length) failure = t("The file is larger than 100 MB.");
    setAttachments([
      ...attachments,
      ...fits.map((file) => ({
        id: `pasted:${++pasted}`,
        name: pastedName(file.name, file.type),
        file,
        preview: file.type.startsWith("image/") ? URL.createObjectURL(file) : undefined,
      })),
    ]);
    composer?.focus();
  }

  function insertEmoji(emoji: string) {
    const start = composer?.selectionStart ?? draft.length;
    const end = composer?.selectionEnd ?? draft.length;
    draft = draft.slice(0, start) + emoji + draft.slice(end);
    tick().then(() => {
      composer?.focus();
      composer?.setSelectionRange(start + emoji.length, start + emoji.length);
    });
    onInput();
  }

  function cancelContext() {
    if (editing) draft = "";
    replyTo = null;
    editing = null;
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      submit();
    } else if (e.key === "Escape" && (replyTo || editing || emojiPicker)) {
      e.preventDefault();
      e.stopPropagation();
      if (emojiPicker) emojiPicker = false;
      else cancelContext();
    }
  }

  async function act(task: () => Promise<unknown>) {
    menu = null;
    failure = "";
    try {
      await task();
    } catch (e) {
      failure = errorMessage(e);
    }
  }

  async function downloadMedia(m: ChatMessage) {
    failure = "";
    try {
      await evolution.saveMedia(target, m.id);
      lightbox = null;
    } catch (e) {
      failure = errorMessage(e);
    }
  }

  function toggleMenu(id: string, kind: "actions" | "react") {
    menu = menu?.id === id && menu.kind === kind ? null : { id, kind };
  }

  function startReply(m: ChatMessage) {
    if (sendingFiles) return;
    menu = null;
    editing = null;
    replyTo = m;
    composer?.focus();
  }

  function startEdit(m: ChatMessage) {
    if (sendingFiles) return;
    setAttachments([]);
    menu = null;
    replyTo = null;
    editing = m;
    draft = m.body;
    composer?.focus();
  }

  function onWindowClick(e: MouseEvent) {
    const target = e.target as Element;
    if (menu && !target.closest?.(".menu, .more, .react")) menu = null;
    if (chatMenu && !target.closest?.(".chat-menu")) chatMenu = false;
    if (emojiPicker && !target.closest?.(".picker, .emoji-btn")) emojiPicker = false;
    if (attachMenu && !target.closest?.(".attach")) attachMenu = false;
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && lightbox) {
      e.preventDefault();
      lightbox = null;
    }
  }

  function openLink(e: MouseEvent, url: string) {
    e.preventDefault();
    openUrl(url).catch((err) => (failure = errorMessage(err)));
  }

  // Voice messages: one plays at a time and the next consecutive one follows.
  let playingId = $state<string | null>(null);
  let autostartId = $state<string | null>(null);

  function audioEnded(m: ChatMessage) {
    const next = nextAudio(messages, m.id);
    playingId = next?.id ?? null;
    autostartId = next?.id ?? null;
  }

  // Photos beside voice messages: the sender in groups, the contact otherwise,
  // ours ("" asks the backend for the account's own photo) on our audios.
  let photos = $state<Record<string, string | null>>({});
  const photoKey = (m: ChatMessage) => (m.from_me ? "" : chat.is_group ? m.sender : null);

  $effect(() => {
    const keys = new Set(messages.filter((m) => m.kind === "audio").map(photoKey));
    untrack(() => {
      for (const key of keys) {
        if (key === null || key in photos) continue;
        photos[key] = null;
        evolution
          .avatar(accountId, key)
          .then((url) => (photos[key] = url))
          .catch(() => {});
      }
    });
  });

  const photoFor = (m: ChatMessage) => {
    const key = photoKey(m);
    return key === null ? avatar : (photos[key] ?? null);
  };

  // Shown in the message itself: an expired file must not hide the chat.
  let mediaErrors = $state<Record<string, string>>({});

  async function loadMedia(m: ChatMessage) {
    try {
      media = { ...media, [m.id]: await evolution.media(target, m.id) };
      delete mediaErrors[m.id];
    } catch (e) {
      mediaErrors = { ...mediaErrors, [m.id]: errorMessage(e) };
    }
  }

  // Images and stickers load as they are shown; other media on request.
  function autoload(node: HTMLElement, m: ChatMessage) {
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) {
        observer.disconnect();
        if (!media[m.id]) loadMedia(m);
      }
    });
    observer.observe(node);
    return { destroy: () => observer.disconnect() };
  }

  const delivered = (m: ChatMessage) => m.status === "sent" || m.status === "delivered" || m.status === "read";
  const canChange = (m: ChatMessage) => m.from_me && !m.revoked && delivered(m);
  const visual = (m: ChatMessage) => !m.revoked && (m.kind === "image" || m.kind === "video" || m.kind === "sticker");
  // A card shows its own text; a document's name is not a caption.
  const caption = (m: ChatMessage) =>
    m.body && !m.details && !(m.kind === "document" && m.body === m.file_name) ? m.body : "";
  const MEDIA_KINDS = new Set<ChatMessage["kind"]>(["image", "video", "audio", "document", "sticker"]);
  // What `evo_retry` can send again: a file from our cached copy.
  const RESENDABLE = new Set<ChatMessage["kind"]>(["text", "image", "video", "audio", "document", "contact", "poll"]);
  // WhatsApp's score for "forwarded many times".
  const FORWARDED_MANY = 5;
  // The app-wide mute also silences media played here.
  const muted = $derived(settingsStore.settings?.system.audio_muted ?? false);
  const KIND_ICONS: Partial<Record<ChatMessage["kind"], IconName>> = {
    location: "location",
    contact: "person",
    poll: "poll",
    event: "event",
    invite: "group",
  };
</script>

<svelte:window onclick={onWindowClick} onkeydown={onWindowKeydown} />

{#snippet meta(m: ChatMessage)}
  <span class="meta">
    {#if m.edited}<span>{t("edited")}</span>{/if}
    <span>{bubbleTime(m.ts, uiLocale())}</span>
    {#if m.from_me}
      <span class="tick" class:read={m.status === "read"} class:bad={statusIcon(m.status) === "alert"} title={statusLabel(m.status, t)}>
        <Icon name={statusIcon(m.status)} size={16} />
      </span>
    {/if}
  </span>
{/snippet}

<section class="conversation" bind:this={conversation} onpaste={onPaste}>
  {#if dragging}
    <div class="drop-zone" role="status">{t("Drop files to attach")}</div>
  {/if}
  <header>
    <Avatar url={avatar} group={chat.is_group} size={40} />
    <div class="title">
      <span class="name">{chat.name}{#if chat.own}<span class="you">&nbsp;({t("You")})</span>{/if}</span>
      {#if typing === "composing"}<span class="typing">{t("typing…")}</span>
      {:else if typing === "recording"}<span class="typing">{t("recording audio…")}</span>{/if}
    </div>
    <div class="chat-menu">
      <button class="icon" aria-label={t("Menu")} aria-expanded={chatMenu} onclick={() => (chatMenu = !chatMenu)}>
        <Icon name="menu" />
      </button>
      {#if chatMenu}
        <div class="menu right" role="menu">
          {#if messages.length && online}
            <button role="menuitem" onclick={requestOlder}>{t("Load older messages from phone")}</button>
          {/if}
          <button role="menuitem" onclick={() => ((chatMenu = false), onclose())}>{t("Close chat")}</button>
        </div>
      {/if}
    </div>
  </header>

  <div class="pane" style:--wa-wallpaper={wallpaper}>
    <div class="messages" bind:this={list} onscroll={onScroll}>
      {#if exhausted}
        <div class="center">
          {#if requestedOlder}
            <span class="notice">{t("Older messages were requested from your phone and will appear when it answers.")}</span>
          {:else}
            <button class="notice" disabled={!online} onclick={requestOlder}>
              {t("Click this notice to load older messages from your phone.")}
            </button>
          {/if}
        </div>
      {/if}
      {#each messages as m, i (m.id)}
        {@const first = startsGroup(messages[i - 1], m)}
        {#if startsDay(messages[i - 1], m)}
          <div class="center"><span class="pill">{dayLabel(m.ts, uiLocale(), t)}</span></div>
        {/if}
        <div class="row" class:mine={m.from_me} class:first class:reacted={m.reactions.length > 0}>
          <div class="bubble" class:tail={first} class:visual={visual(m)} class:sticker={m.kind === "sticker" && !m.revoked}>
            {#if !m.revoked}
              <button class="more" aria-label={t("Message actions")} onclick={() => toggleMenu(m.id, "actions")}>
                <Icon name="down" size={20} />
              </button>
            {/if}
            {#if chat.is_group && !m.from_me && first}
              <span class="sender" style:color={senderColor(m.sender)}>{m.sender_name}</span>
            {/if}
            {#if m.forwarded > 0 && !m.revoked}
              <span class="forwarded">
                <Icon name="forward" size={14} />{m.forwarded >= FORWARDED_MANY ? t("Forwarded many times") : t("Forwarded")}
              </span>
            {/if}
            {#if m.quote}
              {@const q = m.quote}
              {@const color = q.from_me ? null : senderColor(q.sender)}
              <div class="quote" style:border-left-color={color}>
                <strong style:color>{q.from_me ? t("You") : q.sender_name}</strong>
                <span>{previewText(q.kind, q.text, t) || t("Quoted message")}</span>
              </div>
            {/if}
            {#if m.revoked}
              <p class="text deleted"><em>{t("This message was deleted")}</em>{@render meta(m)}</p>
            {:else}
              {#if m.kind === "image" || m.kind === "sticker"}
                {#if media[m.id]}
                  <button class="frame image-button" aria-label={kindLabel(m.kind, t)} onclick={() => (lightbox = m)}>
                    <img src={media[m.id]} alt={kindLabel(m.kind, t)} />
                  </button>
                {:else}
                  <button class="placeholder" use:autoload={m} onclick={() => loadMedia(m)} aria-label={kindLabel(m.kind, t)}>
                    <Icon name={m.kind === "sticker" ? "emoji" : "photo"} size={40} />
                    {#if mediaErrors[m.id]}<span class="media-error">{mediaErrors[m.id]}</span>{/if}
                  </button>
                {/if}
              {:else if m.kind === "video"}
                {#if media[m.id]}
                  <div class="frame">
                    <!-- svelte-ignore a11y_media_has_caption -->
                    <video controls muted={muted} src={media[m.id]}></video>
                  </div>
                {:else}
                  <button class="placeholder" onclick={() => loadMedia(m)} aria-label={kindLabel(m.kind, t)}>
                    <span class="play"><Icon name="play" size={32} /></span>
                    {#if mediaErrors[m.id]}<span class="media-error">{mediaErrors[m.id]}</span>{/if}
                  </button>
                {/if}
              {:else if m.kind === "audio"}
                <VoiceMessage
                  message={m}
                  src={media[m.id]}
                  error={mediaErrors[m.id]}
                  avatar={photoFor(m)}
                  active={playingId === m.id}
                  autostart={autostartId === m.id}
                  onload={() => loadMedia(m)}
                  onplay={() => ((playingId = m.id), (autostartId = null))}
                  onended={() => audioEnded(m)}
                  {meta}
                />
              {:else if m.kind === "document"}
                <button class="doc" onclick={() => act(() => evolution.saveMedia(target, m.id))}>
                  <Icon name="document" size={30} />
                  <span class="doc-name">{m.file_name || kindLabel(m.kind, t)}</span>
                  <Icon name="download" size={22} />
                </button>
              {:else if m.details?.type === "location"}
                <LocationCard place={m.details} onopen={openLink} />
              {:else if m.details?.type === "contacts"}
                <ContactCard
                  {accountId}
                  card={m.details}
                  onmessage={onopenchat}
                  oncopy={(text) => act(() => navigator.clipboard.writeText(text))}
                />
              {:else if m.details?.type === "poll"}
                <div use:pollVotes={m}>
                  <PollCard
                    question={m.body}
                    poll={m.details}
                    disabled={!online || !delivered(m)}
                    onvote={(options) => vote(m, options)}
                  />
                </div>
              {:else if m.details?.type === "event"}
                <EventCard name={m.body} event={m.details} onopen={openLink} />
              {:else if m.details?.type === "invite"}
                <div class="invite">
                  <Avatar group size={44} />
                  <div class="invite-lines">
                    <span class="invite-label">{kindLabel(m.kind, t)}</span>
                    <strong>{m.body}</strong>
                    {#if m.details.caption}<span>{m.details.caption}</span>{/if}
                    <span>{t("Open it on your phone to join.")}</span>
                  </div>
                </div>
              {:else if m.kind !== "text"}
                <span class="kind">
                  <Icon name={KIND_ICONS[m.kind] ?? "alert"} size={18} />
                  {kindLabel(m.kind, t)}
                </span>
              {/if}
              {#if caption(m)}
                <p class="text">
                  {#each textParts(caption(m), m.mentions) as part, p (p)}{#if part.url}<a class:b={part.bold} class:i={part.italic} class:s={part.strike} href={part.url} onclick={(e) => openLink(e, part.url!)}>{part.text}</a>{:else if part.code}<code class:block={part.block}>{part.text}</code>{:else if part.mention}<span class="mention" class:b={part.bold} class:i={part.italic} class:s={part.strike}>{part.text}</span>{:else if part.bold || part.italic || part.strike}<span class:b={part.bold} class:i={part.italic} class:s={part.strike}>{part.text}</span>{:else}{part.text}{/if}{/each}{@render meta(m)}
                </p>
              {:else if m.kind === "audio"}
                <!-- The player shows the time and status. -->
              {:else if visual(m) && !m.buttons.length}
                <span class="overlay">{@render meta(m)}</span>
              {:else}
                <p class="text">{@render meta(m)}</p>
              {/if}
              {#if m.buttons.length}
                <div class="buttons">
                  {#each m.buttons as b, i (i)}
                    {#if b.section && b.section !== m.buttons[i - 1]?.section}
                      <strong class="section">{b.section}</strong>
                    {/if}
                    {#if b.url}
                      <a href={b.url} onclick={(e) => openLink(e, b.url)}><Icon name="external" size={18} />{b.text}</a>
                    {:else if b.copy}
                      <button title={b.copy} onclick={() => act(() => navigator.clipboard.writeText(b.copy))}>
                        <Icon name="copy" size={18} />{b.text}
                      </button>
                    {:else if b.reply && !m.from_me}
                      <button disabled={!online || answering} onclick={() => answer(m, i)}>
                        <Icon name="reply" size={18} />
                        <span class="row-text">{b.text}{#if b.description}<small>{b.description}</small>{/if}</span>
                      </button>
                    {:else}
                      <span><span class="row-text">{b.text}{#if b.description}<small>{b.description}</small>{/if}</span></span>
                    {/if}
                  {/each}
                </div>
              {/if}
            {/if}
          </div>
          {#if !m.revoked}
            <button class="react" aria-label={t("React")} onclick={() => toggleMenu(m.id, "react")}><Icon name="emoji" size={20} /></button>
          {/if}
          {#if m.reactions.length}
            <span class="reactions" class:own={m.reactions.some((r) => r.mine)}>
              {#each m.reactions as r (r.emoji)}<span>{r.emoji}</span>{/each}
              {#if m.reactions.reduce((n, r) => n + r.count, 0) > 1}<span class="count">{m.reactions.reduce((n, r) => n + r.count, 0)}</span>{/if}
            </span>
          {/if}
          {#if menu?.id === m.id && menu.kind === "react"}
            <div class="menu tray" role="menu">
              {#each QUICK_REACTIONS as emoji (emoji)}
                {@const mine = m.reactions.some((r) => r.mine && r.emoji === emoji)}
                <!-- Choosing our own reaction again takes it back. -->
                <button role="menuitem" class:on={mine} onclick={() => act(() => evolution.react(target, m.id, mine ? "" : emoji))}>{emoji}</button>
              {/each}
              {#if m.reactions.some((r) => r.mine)}
                <button role="menuitem" title={t("Remove reaction")} onclick={() => act(() => evolution.react(target, m.id, ""))}>
                  <Icon name="close" size={18} />
                </button>
              {/if}
            </div>
          {:else if menu?.id === m.id}
            <div class="menu" role="menu">
              <button role="menuitem" onclick={() => startReply(m)}>{t("Reply")}</button>
              {#if m.body}<button role="menuitem" onclick={() => act(() => navigator.clipboard.writeText(m.body))}>{t("Copy")}</button>{/if}
              <button role="menuitem" onclick={() => toggleMenu(m.id, "react")}>{t("React")}</button>
              {#if MEDIA_KINDS.has(m.kind)}
                <button role="menuitem" onclick={() => act(() => evolution.saveMedia(target, m.id))}>{t("Download")}</button>
              {/if}
              {#if canChange(m) && m.kind === "text"}<button role="menuitem" onclick={() => startEdit(m)}>{t("Edit")}</button>{/if}
              {#if m.from_me && (m.status === "failed" || m.status === "unknown") && RESENDABLE.has(m.kind)}
                <button role="menuitem" onclick={() => act(() => evolution.retry(target, m.id))}>
                  {m.status === "unknown" ? t("Send again (it may already have been sent)") : t("Send again")}
                </button>
              {/if}
              {#if m.from_me && (m.status === "failed" || m.status === "unknown")}
                <button role="menuitem" class="danger" onclick={() => act(() => evolution.discard(target, m.id))}>
                  {t("Remove")}
                </button>
              {/if}
              {#if canChange(m)}
                <button role="menuitem" class="danger" onclick={() => act(() => evolution.remove(target, m.id))}>
                  {t("Delete for everyone")}
                </button>
              {/if}
            </div>
          {/if}
        </div>
      {/each}
    </div>

    {#if !atBottom}
      <button class="to-bottom" aria-label={t("Scroll to the newest message")} onclick={scrollToBottom}>
        <Icon name="down" />
      </button>
    {/if}

    <footer>
      {#if failure}<p class="error" role="alert">{failure}</p>{/if}
      {#if emojiPicker}
        <div class="picker" role="listbox" aria-label={t("Emoji")}>
          {#each EMOJIS as emoji, e (e)}
            <button role="option" aria-selected="false" onclick={() => insertEmoji(emoji)}>{emoji}</button>
          {/each}
        </div>
      {/if}
      <div class="bar">
        {#if attachments.length}
          <ul class="attachments" aria-label={t("Attachments")}>
            {#each attachments as item (item.id)}
              <li>
                {#if item.preview}<img src={item.preview} alt="" />{/if}
                <span>{item.name}</span>
                <button class="icon" aria-label={t("Remove attachment: {name}", { name: item.name })}
                  disabled={sendingFiles} onclick={() => setAttachments(attachments.filter((queued) => queued !== item))}>
                  <Icon name="close" />
                </button>
              </li>
            {/each}
          </ul>
        {/if}
        {#if sendingFiles}<p role="status">{t("Sending attachment…")}</p>{/if}
        {#if replyTo || editing}
          <div class="context">
            <div class="quote">
              <strong>{editing ? t("Editing message") : replyTo?.from_me ? t("You") : replyTo?.sender_name || chat.name}</strong>
              <span>{previewText((editing ?? replyTo)!.kind, (editing ?? replyTo)!.body, t)}</span>
            </div>
            <button class="icon" aria-label={t("Cancel")} disabled={sendingFiles} onclick={cancelContext}><Icon name="close" /></button>
          </div>
        {/if}
        <div class="compose">
          <div class="attach">
            <button
              class="icon"
              title={t("Attach")}
              aria-label={t("Attach")}
              aria-expanded={attachMenu}
              disabled={!online || !!editing || sendingFiles || attachments.length > 0}
              onclick={() => (attachMenu = !attachMenu)}
            >
              <Icon name="attach" />
            </button>
            {#if attachMenu}
              <div class="menu up" role="menu">
                <button role="menuitem" onclick={attach}><Icon name="document" size={20} />{t("Attach file")}</button>
                <button role="menuitem" onclick={() => openDialog("contact")}><Icon name="person" size={20} />{t("Contact")}</button>
                <button role="menuitem" onclick={() => openDialog("poll")}><Icon name="poll" size={20} />{t("Poll")}</button>
              </div>
            {/if}
          </div>
          <button
            class="icon emoji-btn"
            aria-label={t("Emoji")}
            aria-expanded={emojiPicker}
            disabled={!online || sendingFiles}
            onclick={() => (emojiPicker = !emojiPicker)}
          >
            <Icon name="emoji" />
          </button>
          <textarea
            bind:this={composer}
            rows="1"
            placeholder={online ? t("Type a message") : t("Offline: messages cannot be sent now")}
            disabled={!online || sendingFiles}
            bind:value={draft}
            oninput={onInput}
            onkeydown={onKeydown}
          ></textarea>
          <button
            class="icon send"
            class:ready={!!draft.trim() || attachments.length > 0}
            aria-label={editing ? t("Save") : t("Send")}
            disabled={!online || sendingFiles || (!draft.trim() && !attachments.length)}
            onclick={submit}
          >
            <Icon name={editing ? "check" : "send"} />
          </button>
        </div>
      </div>
    </footer>
  </div>
  {#if dialog === "poll"}
    <PollDialog onsend={sendPoll} onclose={() => (dialog = null)} />
  {:else if dialog === "contact"}
    <ContactDialog {accountId} onsend={sendContacts} onclose={() => (dialog = null)} />
  {/if}
</section>

{#if lightbox && media[lightbox.id]}
  <div class="lightbox" role="dialog" aria-modal="true" aria-label={kindLabel(lightbox.kind, t)} tabindex="-1">
    <button class="lightbox-close" title={t("Close")} aria-label={t("Close")} onclick={(e) => (e.stopPropagation(), (lightbox = null))}>
      <Icon name="close" size={28} />
    </button>
    <img src={media[lightbox.id]} alt={kindLabel(lightbox.kind, t)} />
    <button class="lightbox-download" title={t("Download")} aria-label={t("Download")} onclick={(e) => (e.stopPropagation(), downloadMedia(lightbox!))}>
      <Icon name="download" size={24} />
    </button>
  </div>
{/if}

<style>
  .conversation {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    height: 100%;
    background: var(--wa-chat-bg);
  }
  .drop-zone {
    position: absolute;
    inset: 8px;
    z-index: 10;
    display: grid;
    place-items: center;
    border: 3px dashed var(--accent);
    border-radius: 12px;
    background: var(--wa-panel);
    color: var(--wa-text);
    font-size: 20px;
    pointer-events: none;
  }
  .attachments {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    max-height: 140px;
    overflow: auto;
    list-style: none;
    margin: 0;
    padding: 8px;
  }
  .attachments li {
    display: flex;
    align-items: center;
    max-width: 100%;
    border: 1px solid var(--wa-border);
    border-radius: 8px;
    padding-left: 12px;
  }
  .attachments li:has(img) {
    padding-left: 4px;
  }
  .attachments img {
    flex: none;
    width: 40px;
    height: 40px;
    margin: 4px 8px 4px 0;
    border-radius: 6px;
    object-fit: cover;
  }
  .attachments span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 64px;
    padding: 0 16px;
    border-bottom: 1px solid var(--wa-border);
    background: var(--wa-panel);
  }
  .title {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .name {
    overflow: hidden;
    font-size: 16px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .you {
    color: var(--wa-secondary);
  }
  .typing {
    color: var(--wa-green);
    font-size: 13px;
  }
  .icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 40px;
    height: 40px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: none;
    color: var(--wa-icon);
    cursor: pointer;
  }
  .icon:hover:not(:disabled),
  .icon[aria-expanded="true"] {
    background: var(--wa-active);
  }
  .icon:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .chat-menu {
    position: relative;
  }
  .pane {
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
  .pane::before {
    position: absolute;
    inset: 0;
    background: var(--wa-doodle);
    content: "";
    pointer-events: none;
    -webkit-mask-image: var(--wa-wallpaper);
    mask-image: var(--wa-wallpaper);
  }
  .messages {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 12px clamp(16px, 7%, 72px) 8px;
  }
  .center {
    display: flex;
    justify-content: center;
    margin: 12px 0 8px;
  }
  .pill,
  .notice {
    padding: 6px 12px;
    border-radius: 8px;
    background: var(--wa-pill);
    box-shadow: var(--wa-bubble-shadow);
    color: var(--wa-secondary);
    font-size: 12.5px;
  }
  .notice {
    max-width: 480px;
    border: 0;
    background: var(--wa-notice);
    color: var(--wa-notice-text);
    text-align: center;
  }
  button.notice {
    cursor: pointer;
  }
  button.notice:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .row {
    position: relative;
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 2px;
  }
  .row.first {
    margin-top: 10px;
  }
  .row.reacted {
    margin-bottom: 18px;
  }
  .row.mine {
    flex-direction: row-reverse;
  }
  .bubble {
    position: relative;
    max-width: min(560px, 65%);
    padding: 6px 7px 8px 9px;
    border-radius: 8px;
    background: var(--wa-bubble-in);
    box-shadow: var(--wa-bubble-shadow);
    overflow-wrap: anywhere;
  }
  .mine .bubble {
    background: var(--wa-bubble-out);
  }
  .bubble.tail {
    border-top-left-radius: 0;
  }
  .mine .bubble.tail {
    border-top-left-radius: 8px;
    border-top-right-radius: 0;
  }
  .bubble.tail::before {
    position: absolute;
    top: 0;
    left: -8px;
    width: 8px;
    height: 13px;
    background: inherit;
    clip-path: polygon(0 0, 100% 0, 100% 100%);
    content: "";
  }
  .mine .bubble.tail::before {
    right: -8px;
    left: auto;
    clip-path: polygon(0 0, 100% 0, 0 100%);
  }
  .bubble.visual {
    padding: 3px;
  }
  .bubble.sticker {
    background: none;
    box-shadow: none;
  }
  .bubble.sticker::before {
    display: none;
  }
  .more {
    position: absolute;
    top: 2px;
    right: 2px;
    z-index: 2;
    display: grid;
    padding: 0 0 4px 12px;
    border: 0;
    border-radius: 0 8px 0 16px;
    background: radial-gradient(at top right, var(--wa-bubble-in) 60%, transparent 80%);
    color: var(--wa-secondary);
    opacity: 0;
    cursor: pointer;
  }
  .mine .more {
    background: radial-gradient(at top right, var(--wa-bubble-out) 60%, transparent 80%);
  }
  .bubble.visual .more {
    background: none;
    color: #fff;
    filter: drop-shadow(0 0 2px rgb(0 0 0 / 60%));
  }
  .row:hover .more,
  .row:hover .react {
    opacity: 1;
  }
  .react {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: rgb(0 0 0 / 15%);
    color: var(--wa-text);
    opacity: 0;
    cursor: pointer;
  }
  .sender {
    display: block;
    margin-bottom: 2px;
    font-size: 13px;
    font-weight: 600;
  }
  .quote {
    margin: 0 0 4px;
    padding: 6px 8px;
    border-left: 4px solid var(--wa-green);
    border-radius: 6px;
    background: var(--wa-quote-bg);
    color: var(--wa-secondary);
    font-size: 13px;
  }
  .bubble .quote {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .bubble .quote strong {
    color: var(--wa-green);
    font-weight: 600;
  }
  .bubble .quote span {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .text {
    /* Holds the floated time, which sits on the last line when it fits. */
    display: flow-root;
    margin: 0;
    font-size: 14.2px;
    line-height: 19px;
    white-space: pre-wrap;
  }
  .text a {
    color: var(--wa-tick-read);
  }
  .text .b {
    font-weight: 600;
  }
  .text .i {
    font-style: italic;
  }
  .text .s {
    text-decoration: line-through;
  }
  .text code {
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--wa-quote-bg);
    font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
    font-size: 13px;
  }
  .text code.block {
    display: block;
    margin: 2px 0;
    padding: 6px 8px;
    white-space: pre-wrap;
  }
  .mention {
    color: var(--wa-tick-read);
  }
  .forwarded {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-bottom: 2px;
    color: var(--wa-secondary);
    font-size: 12.5px;
    font-style: italic;
  }
  .bubble.visual > .forwarded {
    padding: 2px 5px 0;
  }
  .deleted {
    color: var(--wa-secondary);
  }
  .meta {
    position: relative;
    top: 5px;
    float: right;
    display: flex;
    align-items: center;
    gap: 3px;
    margin: 0 0 0 10px;
    color: var(--wa-meta);
    font-size: 11px;
    line-height: 15px;
    white-space: nowrap;
  }
  .tick {
    display: flex;
  }
  .tick.read {
    color: var(--wa-tick-read);
  }
  .tick.bad {
    color: var(--wa-danger);
  }
  .overlay {
    position: absolute;
    right: 8px;
    bottom: 6px;
    padding: 0 4px;
    border-radius: 6px;
    background: rgb(0 0 0 / 35%);
  }
  .overlay .meta {
    top: 0;
    margin: 0;
    color: #fff;
  }
  .overlay .tick.read {
    color: var(--wa-tick-read);
  }
  /* Text beside media wraps at the media's width, as in WhatsApp Web,
     instead of widening the bubble past it. */
  .bubble.visual > :is(.sender, .forwarded, .quote, .text, .buttons) {
    box-sizing: border-box;
    width: 0;
    min-width: 100%;
  }
  .bubble.visual > .text {
    padding: 4px 5px 2px;
  }
  /* The media has fixed bounds: a percentage max-width is ignored while the
     bubble measures its content, which stretched the bubble to its own
     max-width beside the media. The frame clips it, centered, in a narrower
     bubble. */
  .frame {
    display: flex;
    align-items: flex-start;
    justify-content: center;
    max-width: 100%;
    overflow: hidden;
    border-radius: 6px;
  }
  .bubble img,
  .bubble video {
    display: block;
    max-width: 330px;
    max-height: 330px;
  }
  /* Tiny or extreme images are cropped to a usable thumbnail, as in
     WhatsApp Web; the lightbox shows them whole. */
  .bubble:not(.sticker) .image-button img {
    min-width: 240px;
    min-height: 100px;
    object-fit: cover;
  }
  .image-button {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    cursor: zoom-in;
  }
  .bubble.sticker img {
    max-width: 160px;
  }
  .placeholder {
    display: grid;
    place-content: center;
    place-items: center;
    gap: 6px;
    width: 240px;
    height: 180px;
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: var(--wa-quote-bg);
    color: var(--wa-secondary);
  }
  button.placeholder {
    cursor: pointer;
  }
  .play {
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    border-radius: 50%;
    background: rgb(0 0 0 / 45%);
    color: #fff;
  }
  .media-error {
    font-size: 12px;
    text-align: center;
  }
  .lightbox {
    position: fixed;
    z-index: 20;
    inset: 0;
    display: grid;
    place-items: center;
    padding: 48px;
    background: rgb(0 0 0 / 82%);
  }
  .lightbox > img {
    max-width: min(100%, 1200px);
    max-height: 100%;
    object-fit: contain;
    border-radius: 4px;
    box-shadow: 0 8px 36px rgb(0 0 0 / 45%);
  }
  .lightbox-close,
  .lightbox-download {
    position: absolute;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 42px;
    height: 42px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: rgb(0 0 0 / 55%);
    color: #fff;
    cursor: pointer;
  }
  .lightbox-close {
    top: 16px;
    right: 16px;
  }
  .lightbox-download {
    right: 16px;
    bottom: 16px;
  }
  .doc {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 240px;
    margin-bottom: 4px;
    padding: 10px;
    border: 0;
    border-radius: 6px;
    background: var(--wa-quote-bg);
    color: var(--wa-text);
    text-align: left;
    cursor: pointer;
  }
  .doc-name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .kind {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--wa-secondary);
  }
  .invite {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 300px;
    max-width: 100%;
    box-sizing: border-box;
    padding: 10px;
    border-radius: 6px;
    background: var(--wa-quote-bg);
  }
  .invite-lines {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    color: var(--wa-secondary);
    font-size: 13px;
  }
  .invite-lines strong {
    color: var(--wa-text);
    font-size: 15px;
    font-weight: 500;
  }
  .invite-label {
    color: var(--wa-green);
    font-weight: 600;
  }
  /* Business buttons and list rows: links open, quick replies answer and
     the rest are labels. */
  .buttons {
    display: grid;
    margin-top: 6px;
  }
  .buttons > * {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 9px 8px 6px;
    border-top: 1px solid var(--wa-border);
    color: var(--wa-secondary);
    font-size: 14px;
    text-align: center;
    overflow-wrap: anywhere;
  }
  .buttons a,
  .buttons button {
    color: var(--wa-tick-read);
    text-decoration: none;
  }
  .buttons button {
    border-width: 1px 0 0;
    border-style: solid;
    background: none;
    font: inherit;
    font-size: 14px;
    cursor: pointer;
  }
  .buttons button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .buttons a:hover,
  .buttons button:hover:not(:disabled) {
    text-decoration: underline;
  }
  .buttons .section {
    justify-content: flex-start;
    padding: 9px 2px 4px;
    color: var(--wa-green);
    font-size: 13px;
    font-weight: 600;
    text-align: left;
  }
  .row-text {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .row-text small {
    color: var(--wa-secondary);
    font-size: 12.5px;
  }
  .reactions {
    position: absolute;
    bottom: -18px;
    left: 10px;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 1px 6px;
    border: 2px solid var(--wa-chat-bg);
    border-radius: 12px;
    background: var(--wa-pill);
    font-size: 14px;
  }
  .mine .reactions {
    right: 10px;
    left: auto;
  }
  .reactions .count {
    color: var(--wa-secondary);
    font-size: 12px;
  }
  /* We reacted too. */
  .reactions.own {
    background: var(--wa-chip-on);
  }
  .menu.tray button.on {
    background: var(--wa-active);
  }
  .menu {
    position: absolute;
    top: 28px;
    z-index: 10;
    display: flex;
    flex-direction: column;
    min-width: 200px;
    padding: 8px;
    border-radius: 16px;
    background: var(--wa-menu);
    box-shadow: var(--wa-menu-shadow);
  }
  .row:not(.mine) .menu {
    left: 24px;
  }
  .row.mine .menu,
  .menu.right {
    right: 0;
  }
  .menu.right {
    top: 44px;
  }
  .attach {
    position: relative;
  }
  .menu.up {
    top: auto;
    bottom: 48px;
    left: 0;
  }
  .menu.up button {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .menu.tray {
    top: -46px;
    flex-direction: row;
    min-width: 0;
    padding: 4px 8px;
    border-radius: 24px;
  }
  .menu button {
    padding: 10px 12px;
    border: 0;
    border-radius: 8px;
    background: none;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }
  .menu.tray button {
    display: grid;
    place-items: center;
    padding: 4px 6px;
    border-radius: 50%;
    font-size: 22px;
  }
  .menu button:hover {
    background: var(--wa-hover);
  }
  .menu .danger {
    color: var(--wa-danger);
  }
  .to-bottom {
    position: absolute;
    right: 24px;
    bottom: 84px;
    z-index: 3;
    display: grid;
    place-items: center;
    width: 42px;
    height: 42px;
    border: 0;
    border-radius: 50%;
    background: var(--wa-pill);
    box-shadow: var(--wa-menu-shadow);
    color: var(--wa-secondary);
    cursor: pointer;
  }
  footer {
    position: relative;
    padding: 4px 16px 12px;
  }
  .error {
    margin: 0 0 6px;
    padding: 6px 12px;
    border-radius: 8px;
    background: var(--wa-pill);
    color: var(--wa-danger);
    font-size: 13px;
  }
  .picker {
    position: absolute;
    bottom: 72px;
    left: 16px;
    z-index: 5;
    display: grid;
    grid-template-columns: repeat(10, 36px);
    gap: 2px;
    max-height: 240px;
    padding: 10px;
    overflow-y: auto;
    border-radius: 16px;
    background: var(--wa-menu);
    box-shadow: var(--wa-menu-shadow);
  }
  .picker button {
    width: 36px;
    height: 36px;
    padding: 0;
    border: 0;
    border-radius: 8px;
    background: none;
    font-size: 22px;
    cursor: pointer;
  }
  .picker button:hover {
    background: var(--wa-hover);
  }
  .bar {
    border-radius: 26px;
    background: var(--wa-pill);
    box-shadow: var(--wa-bubble-shadow);
  }
  .context {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 8px 0 12px;
  }
  .context .quote {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    margin: 0;
  }
  .context .quote strong {
    color: var(--wa-green);
  }
  .context .quote span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .compose {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    padding: 6px 6px;
  }
  textarea {
    /* The auto height comes from scrollHeight, which includes the padding. */
    box-sizing: border-box;
    flex: 1;
    height: 40px;
    min-height: 40px;
    margin: 0 6px;
    padding: 9px 0;
    border: 0;
    outline: 0;
    background: none;
    color: var(--wa-text);
    font: inherit;
    font-size: 15px;
    line-height: 22px;
    resize: none;
  }
  textarea::placeholder {
    color: var(--wa-secondary);
  }
  .send.ready {
    background: var(--wa-green);
    color: var(--wa-on-green);
  }
  .send.ready:hover {
    background: var(--wa-green);
  }
</style>
