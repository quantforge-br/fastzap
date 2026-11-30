// FastZap bridge injected into web.whatsapp.com before any page script.
// It may only call the `wa_*` commands allowed by capabilities/whatsapp-remote.json.
(() => {
  if (window.__FASTZAP__) return;
  if (location.hostname !== "web.whatsapp.com") return;

  const internals = () => window.__TAURI_INTERNALS__;
  const invoke = (cmd, args = {}) => {
    const tauri = internals();
    if (!tauri || typeof tauri.invoke !== "function") return Promise.resolve(null);
    return tauri.invoke(cmd, args).catch((error) => {
      console.warn("[FastZap]", cmd, error);
      return null;
    });
  };

  // ---- Unread count from the page title (same rule as ZapZap). ----
  let lastTitle = null;
  const reportTitle = () => {
    const title = document.title || "";
    if (title === lastTitle) return;
    lastTitle = title;
    invoke("wa_title_changed", { title });
  };
  const watchTitle = () => {
    reportTitle();
    const target = document.querySelector("head") || document.documentElement;
    new MutationObserver(reportTitle).observe(target, {
      subtree: true,
      childList: true,
      characterData: true,
    });
  };

  // ---- Notifications are routed to the native backend. ----
  const notifications = new Map();
  // The backend does not report every native close, so the map is bounded:
  // a tag replaces its previous notification, and the oldest entries go.
  const MAX_NOTIFICATIONS = 100;
  // Desktop notifications outlive page reloads, so ids carry a random
  // per-document prefix (kept below 2^53) instead of restarting at 1.
  const notificationIdBase = Math.floor(Math.random() * 2 ** 32) * 2 ** 20;
  let nextNotificationId = 1;

  const toDataUrl = async (url) => {
    if (!url) return null;
    if (url.startsWith("data:")) return url;
    try {
      const response = await fetch(url);
      const blob = await response.blob();
      if (blob.size > 2 * 1024 * 1024) return null;
      return await new Promise((resolve) => {
        const reader = new FileReader();
        reader.onload = () => resolve(reader.result);
        reader.onerror = () => resolve(null);
        reader.readAsDataURL(blob);
      });
    } catch (_error) {
      return null;
    }
  };

  class FastZapNotification extends EventTarget {
    constructor(title, options = {}) {
      super();
      this.title = String(title ?? "");
      this.body = String(options.body ?? "");
      this.tag = String(options.tag ?? "");
      this.icon = options.icon ?? "";
      this.data = options.data;
      this.silent = Boolean(options.silent);
      this.onclick = null;
      this.onclose = null;
      this.onshow = null;
      this.onerror = null;
      this._id = notificationIdBase + nextNotificationId++;
      if (this.tag) {
        for (const [id, other] of notifications) {
          if (other.tag === this.tag) notifications.delete(id);
        }
      }
      notifications.set(this._id, this);
      if (notifications.size > MAX_NOTIFICATIONS) {
        notifications.delete(notifications.keys().next().value);
      }
      toDataUrl(this.icon).then((icon) =>
        // Closed while the icon was being read: nothing to show.
        notifications.has(this._id) &&
        invoke("wa_notify", {
          notification: {
            id: this._id,
            title: this.title,
            body: this.body,
            tag: this.tag,
            icon,
            silent: this.silent,
          },
        }),
      );
      queueMicrotask(() => this._fire("show"));
    }

    static get permission() {
      return "granted";
    }

    static requestPermission(callback) {
      if (typeof callback === "function") callback("granted");
      return Promise.resolve("granted");
    }

    static get maxActions() {
      return 0;
    }

    close() {
      if (!notifications.delete(this._id)) return;
      invoke("wa_notification_close", { id: this._id });
      this._fire("close");
    }

    _fire(type) {
      const event = new Event(type);
      const handler = this["on" + type];
      if (typeof handler === "function") handler.call(this, event);
      this.dispatchEvent(event);
    }
  }

  try {
    Object.defineProperty(window, "Notification", {
      configurable: true,
      writable: true,
      value: FastZapNotification,
    });
  } catch (_error) {
    window.Notification = FastZapNotification;
  }

  // ---- App shortcuts must work while the remote page has focus. ----
  const shortcutFor = (event) => {
    const ctrl = event.ctrlKey || event.metaKey;
    const key = event.key;
    if (event.key === "F5") return "reload";
    if (event.key === "F11") return "fullscreen";
    if (!ctrl) return null;
    if (event.altKey) {
      if (key === "1") return "theme_auto";
      if (key === "2") return "theme_light";
      if (key === "3") return "theme_dark";
      return null;
    }
    if (event.shiftKey) {
      if (key === "V" || key === "v") return "paste_plain_text";
      if (key === "?") return "show_shortcuts";
      if (key === "I" || key === "i") return "devtools";
      // `+` needs Shift on many layouts (US, UK).
      if (key === "+") return "zoom_in";
      return null;
    }
    switch (key.toLowerCase()) {
      case "q": return "quit";
      case "w": return "hide";
      case "p": return "settings";
      case "0": return "zoom_reset";
      case "+": case "=": return "zoom_in";
      case "-": return "zoom_out";
      case "g": return "toggle_grid";
      case "j": return "downloads";
      case "u": return "add_account";
      case "m": return "open_chat_by_number";
      case "n": return "new_chat";
      case "/": case "?": return "show_shortcuts";
      default:
        if (/^[1-9]$/.test(key)) return "account_" + key;
        return null;
    }
  };

  window.addEventListener(
    "keydown",
    (event) => {
      if (!event.isTrusted) return;
      const action = shortcutFor(event);
      if (!action) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      invoke("wa_shortcut", { action });
    },
    true,
  );

  // ---- Plain-text paste (ported from ZapZap's WebView._plain_text_paste_script). ----
  const editableAncestor = (node) => {
    let element = node;
    if (element && element.nodeType !== Node.ELEMENT_NODE) element = element.parentElement;
    while (element && element !== document.documentElement) {
      if (element.isContentEditable) return element;
      element = element.parentElement;
    }
    return null;
  };

  const pastePlainText = (text) => {
    const active = document.activeElement;
    const selection = window.getSelection();
    const tag = active ? active.tagName : "";
    const inputType = String((active && active.type) || "text").toLowerCase();
    const textInput =
      active &&
      (tag === "TEXTAREA" ||
        (tag === "INPUT" &&
          !["button", "checkbox", "file", "hidden", "image", "radio", "reset", "submit"].includes(
            inputType,
          )));

    if (textInput) {
      try {
        active.focus({ preventScroll: true });
      } catch (_error) {
        active.focus();
      }
      const start = active.selectionStart ?? active.value.length;
      const end = active.selectionEnd ?? start;
      try {
        active.setRangeText(text, start, end, "end");
      } catch (_error) {
        // Email and number inputs have no selection API.
        return document.execCommand("insertText", false, text);
      }
      active.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: text }));
      return true;
    }

    const editor =
      (active && active.isContentEditable ? active : null) ||
      editableAncestor(selection && selection.anchorNode) ||
      editableAncestor(selection && selection.focusNode);
    if (!editor) return false;

    let range = null;
    if (selection && selection.rangeCount > 0) {
      const candidate = selection.getRangeAt(0).cloneRange();
      const container = candidate.commonAncestorContainer;
      const containerElement =
        container.nodeType === Node.ELEMENT_NODE ? container : container.parentElement;
      if (containerElement && (containerElement === editor || editor.contains(containerElement))) {
        range = candidate;
      }
    }

    try {
      editor.focus({ preventScroll: true });
    } catch (_error) {
      editor.focus();
    }
    if (!selection) return false;
    selection.removeAllRanges();
    if (!range) {
      range = document.createRange();
      range.selectNodeContents(editor);
      range.collapse(false);
    }
    selection.addRange(range);

    // WhatsApp's composer is a Lexical editor: let it handle a synthetic paste first.
    try {
      if (editor.hasAttribute("data-lexical-editor")) {
        const pasteData = new DataTransfer();
        pasteData.setData("text/plain", text);
        const pasteEvent = new ClipboardEvent("paste", {
          clipboardData: pasteData,
          bubbles: true,
          cancelable: true,
        });
        editor.dispatchEvent(pasteEvent);
        if (pasteEvent.defaultPrevented) return true;
      }
    } catch (_error) {
      // Fall back to DOM insertion.
    }

    try {
      if (text.includes("\n")) {
        const lines = text.split("\n");
        let inserted = false;
        for (let index = 0; index < lines.length; index++) {
          if (index > 0) {
            if (!document.execCommand("insertLineBreak", false, null)) return inserted;
            inserted = true;
          }
          if (lines[index]) {
            if (!document.execCommand("insertText", false, lines[index])) return inserted;
            inserted = true;
          }
        }
        return true;
      }
      if (document.execCommand("insertText", false, text)) return true;
    } catch (_error) {
      // Fall back to direct range insertion below.
    }

    range = selection.getRangeAt(0);
    range.deleteContents();
    const node = document.createTextNode(text);
    range.insertNode(node);
    range.setStartAfter(node);
    range.collapse(true);
    selection.removeAllRanges();
    selection.addRange(range);
    editor.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: text }));
    return true;
  };

  // ---- Small actions requested by the native side. ----
  const dispatchKey = (init) => {
    document.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));
  };

  // WhatsApp's own click handler opens the link. Before the chat list is
  // mounted the anchor would navigate instead, which FastZap refuses.
  const LINK_WAIT_MS = 30000;
  const openDeepLink = (href, waited = 0) => {
    if (!document.querySelector("#side") && waited < LINK_WAIT_MS) {
      setTimeout(() => openDeepLink(href, waited + 500), 500);
      return;
    }
    const a = document.createElement("a");
    a.href = href;
    document.body.appendChild(a);
    a.click();
    a.remove();
  };

  const showToast = (message, duration = 1000) => {
    const toast = document.createElement("div");
    Object.assign(toast.style, {
      position: "fixed",
      bottom: "20px",
      left: "50%",
      transform: "translateX(-50%)",
      padding: "10px 20px",
      backgroundColor: "#333",
      color: "#fff",
      borderRadius: "5px",
      fontSize: "14px",
      zIndex: "9999",
      boxShadow: "0 2px 10px rgba(0, 0, 0, 0.1)",
    });
    toast.innerText = message;
    document.body.appendChild(toast);
    setTimeout(() => toast.remove(), duration);
  };

  const readProfilePhoto = () => {
    const header = document.querySelector('header[data-testid="chatlist-header"]');
    if (!header) return null;
    const image = Array.from(header.querySelectorAll("img"))
      .reverse()
      .find((node) => {
        const src = node.currentSrc || node.src || "";
        return src && src.startsWith("http") && node.naturalWidth > 16;
      });
    return image ? image.currentSrc || image.src : null;
  };

  // ---- File drops replayed from the native side (Linux). ----
  // WebKitGTK gives the page OS file drops without File objects, so the
  // native side sends each dropped file in base64 chunks (webview/file_drop.rs)
  // and the drop is dispatched again here with real files.
  const fileDrops = new Map();

  const decodeBase64 = (data) => {
    const binary = atob(data);
    const bytes = new Uint8Array(binary.length);
    for (let index = 0; index < binary.length; index++) bytes[index] = binary.charCodeAt(index);
    return bytes;
  };

  const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

  const fileTransfer = (files) => {
    const dataTransfer = new DataTransfer();
    for (const file of files) dataTransfer.items.add(file);
    // WebKit pins effectAllowed and dropEffect of a constructed DataTransfer
    // to "none", and WhatsApp rejects such a drop: report a copy instead.
    let dropEffect = "copy";
    Object.defineProperty(dataTransfer, "effectAllowed", {
      configurable: true,
      get: () => "all",
      set: () => {},
    });
    Object.defineProperty(dataTransfer, "dropEffect", {
      configurable: true,
      get: () => dropEffect,
      set: (value) => {
        dropEffect = value;
      },
    });
    return dataTransfer;
  };

  const fireDrag = (type, target, x, y, dataTransfer) =>
    target.dispatchEvent(
      new DragEvent(type, {
        bubbles: true,
        cancelable: true,
        composed: true,
        clientX: x,
        clientY: y,
        dataTransfer,
      }),
    );

  const elementAt = (x, y) => document.elementFromPoint(x, y) || document.body;

  // Moves a synthetic drag to (x, y) the way a browser does: the new element
  // is entered before the old one is left, then gets a dragover.
  const dragTo = (state, x, y) => {
    const current = elementAt(x, y);
    if (current !== state.target) {
      fireDrag("dragenter", current, x, y, state.dataTransfer);
      if (state.target) fireDrag("dragleave", state.target, x, y, state.dataTransfer);
      state.target = current;
    }
    fireDrag("dragover", state.target, x, y, state.dataTransfer);
  };

  // An OS file drag hovering the page. WebKitGTK reports it as text/uri-list
  // without "Files", so WhatsApp would show its drop zone only once the drop
  // is replayed; mirror the hover with a placeholder file instead. The real
  // files arrive from the native side on drop (dropEnd); the native side
  // also reports a drag that leaves without a drop (dragLeave), since GTK
  // leaves the page right before a drop as well.
  let hover = null;
  let pageDrag = false;

  const isOsFileDrag = (event) =>
    event.isTrusted &&
    !pageDrag &&
    !!event.dataTransfer &&
    event.dataTransfer.types.includes("text/uri-list") &&
    !event.dataTransfer.types.includes("Files");

  const dragLeave = () => {
    if (hover?.target) fireDrag("dragleave", hover.target, hover.x, hover.y, hover.dataTransfer);
    hover = null;
  };

  const onOsDrag = (event) => {
    if (!isOsFileDrag(event)) return;
    event.stopImmediatePropagation();
    if (event.type === "dragleave") return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "copy";
    if (!hover) hover = { dataTransfer: fileTransfer([new File([], "file")]), target: null };
    hover.x = event.clientX;
    hover.y = event.clientY;
    dragTo(hover, hover.x, hover.y);
  };

  window.addEventListener("dragstart", () => (pageDrag = true), true);
  window.addEventListener("dragend", () => (pageDrag = false), true);
  for (const type of ["dragenter", "dragover", "dragleave"]) {
    window.addEventListener(type, onOsDrag, true);
  }

  const replayDrop = async (files, x, y) => {
    const state = { dataTransfer: fileTransfer(files), target: hover?.target ?? null };
    hover = null;
    if (!state.target) {
      // No hover was mirrored: replay a short one (dragover every 50 ms) so
      // WhatsApp shows its drop zone, which is the only place it accepts
      // the drop.
      for (let tick = 0; tick < 8; tick++) {
        dragTo(state, x, y);
        await delay(50);
      }
    }
    dragTo(state, x, y);
    fireDrag("drop", state.target, x, y, state.dataTransfer);
  };

  const dropBegin = (token) => {
    fileDrops.set(token, []);
  };
  const dropFile = (token, name, type) => {
    fileDrops.get(token)?.push({ name, type, parts: [] });
  };
  const dropChunk = (token, data) => {
    const files = fileDrops.get(token);
    files?.[files.length - 1]?.parts.push(decodeBase64(data));
  };
  const dropEnd = (token, x, y, errors) => {
    const pending = fileDrops.get(token);
    fileDrops.delete(token);
    if (errors && errors.length) showToast(errors.join("\n"), 4000);
    if (!pending || !pending.length) {
      dragLeave();
      return;
    }
    const files = pending.map(({ name, type, parts }) => new File(parts, name, { type }));
    replayDrop(files, x, y).catch((error) => console.warn("[FastZap] file drop", error));
  };

  // ---- QWebChannel shim so the ported theme controller keeps its contract. ----
  const zapZapBridge = {
    on_theme_controller_injection_success: () => invoke("wa_theme_event", { event: "ready" }),
    on_waweb_theme_changed: () => invoke("wa_theme_event", { event: "changed" }),
    on_theme_controller_failure: (message) =>
      invoke("wa_theme_event", { event: "failed", message: String(message || "") }),
    on_quick_accounts_controller_ready: () => invoke("wa_theme_event", { event: "selector_ready" }),
    open_recent_accounts: (x, y, width, height) =>
      invoke("wa_open_account_selector", { rect: [x, y, width, height] }),
  };
  window.qt = { webChannelTransport: {} };
  window.QWebChannel = function QWebChannel(_transport, callback) {
    callback({ objects: { zapZapBridge } });
  };

  window.__FASTZAP__ = {
    invoke,
    pastePlainText,
    openDeepLink,
    showToast,
    readProfilePhoto,
    dropBegin,
    dropFile,
    dropChunk,
    dropEnd,
    dragLeave,
    closeConversation: () => dispatchKey({ key: "Escape" }),
    newChat: () => dispatchKey({ key: "n", code: "KeyN", ctrlKey: true, altKey: true }),
    notificationClicked(id) {
      const notification = notifications.get(id);
      if (!notification) return;
      window.focus();
      notification._fire("click");
    },
    notificationClosed(id) {
      const notification = notifications.get(id);
      if (!notification) return;
      notifications.delete(id);
      notification._fire("close");
    },
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", watchTitle, { once: true });
  } else {
    watchTitle();
  }
})();
