// Close a popup menu on Escape or on a press outside the element that holds
// it and its toggle button (the menu's parent).
export function dismiss(node: HTMLElement, close: () => void) {
  let onClose = close;
  const holder = node.parentElement ?? node;
  const outside = (e: PointerEvent) => {
    if (!holder.contains(e.target as Node)) onClose();
  };
  // Prevented, so the dialog or page under the menu keeps its own Escape.
  const escape = (e: KeyboardEvent) => {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    onClose();
  };
  document.addEventListener("pointerdown", outside, true);
  window.addEventListener("keydown", escape, true);
  return {
    update(next: () => void) {
      onClose = next;
    },
    destroy() {
      document.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("keydown", escape, true);
    },
  };
}
