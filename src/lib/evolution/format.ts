// Pure helpers of the Evolution Go chat UI.
import type { ChatMessage, Connection } from "$lib/ipc";
import type { MessageKind } from "$lib/ipc/generated/MessageKind";
import type { Status } from "$lib/ipc/generated/Status";

import { formatDuration } from "./voice";

type Translate = (source: string, params?: Record<string, string | number>) => string;

/** Label for media and other non-text messages. */
export function kindLabel(kind: MessageKind, t: Translate): string {
  return {
    text: "",
    image: t("Photo"),
    video: t("Video"),
    audio: t("Audio"),
    document: t("Document"),
    sticker: t("Sticker"),
    location: t("Location"),
    contact: t("Contact"),
    poll: t("Poll"),
    event: t("Event"),
    invite: t("Group invitation"),
    unsupported: t("Unsupported message"),
  }[kind];
}

/** One-line preview of a message for chat lists and replies. */
export function previewText(kind: MessageKind, body: string, t: Translate): string {
  const label = kindLabel(kind, t);
  if (!label) return body;
  return body ? `${label}: ${body}` : label;
}

/** Chat list preview text: the body, the audio's duration, or the kind. */
export function listPreview(kind: MessageKind, body: string, seconds: number, t: Translate): string {
  if (body) return body;
  if (kind === "audio" && seconds > 0) return formatDuration(seconds);
  return kindLabel(kind, t);
}

/** Icon of the delivery state of our own messages. */
export function statusIcon(status: Status): "clock" | "check" | "checks" | "alert" {
  return ({ pending: "clock", unknown: "alert", failed: "alert", sent: "check", delivered: "checks", read: "checks" } as const)[status];
}

function sameDay(a: Date, b: Date): boolean {
  return a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
}

/** Time for today's messages, the date otherwise. */
export function listTime(ts: number, locale: string, now = new Date()): string {
  if (!ts) return "";
  const date = new Date(ts * 1000);
  if (sameDay(date, now)) return date.toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" });
  return date.toLocaleDateString(locale, { day: "2-digit", month: "2-digit", year: "2-digit" });
}

export function bubbleTime(ts: number, locale: string): string {
  return ts ? new Date(ts * 1000).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" }) : "";
}

/** Day separators: true when `message` starts a new day after `previous`. */
export function startsDay(previous: ChatMessage | undefined, message: ChatMessage): boolean {
  if (!previous) return true;
  return !sameDay(new Date(previous.ts * 1000), new Date(message.ts * 1000));
}

/** True when `message` opens a run of bubbles from one sender (it gets the tail). */
export function startsGroup(previous: ChatMessage | undefined, message: ChatMessage): boolean {
  return (
    !previous ||
    startsDay(previous, message) ||
    previous.from_me !== message.from_me ||
    (!message.from_me && previous.sender !== message.sender)
  );
}

/** Day separator text: today, yesterday, the weekday within a week, else the date. */
export function dayLabel(ts: number, locale: string, t: Translate, now = new Date()): string {
  const date = new Date(ts * 1000);
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const day = new Date(date.getFullYear(), date.getMonth(), date.getDate());
  const days = Math.round((today.getTime() - day.getTime()) / 86_400_000);
  if (days === 0) return t("Today");
  if (days === 1) return t("Yesterday");
  if (days > 1 && days < 7) return date.toLocaleDateString(locale, { weekday: "long" });
  return date.toLocaleDateString(locale, { day: "2-digit", month: "2-digit", year: "numeric" });
}

/** Text split into plain parts and web links. */
export function linkParts(text: string): { text: string; url?: string }[] {
  const parts: { text: string; url?: string }[] = [];
  let last = 0;
  for (const match of text.matchAll(/\bhttps?:\/\/[^\s<>"]+[^\s<>".,;:!?)\]'}]/gi)) {
    const start = match.index ?? 0;
    if (start > last) parts.push({ text: text.slice(last, start) });
    parts.push({ text: match[0], url: match[0] });
    last = start + match[0].length;
  }
  if (last < text.length) parts.push({ text: text.slice(last) });
  return parts;
}

// Sender name colors in groups, as WhatsApp gives each member one.
const SENDER_COLORS = ["#06cf9c", "#d88deb", "#fc9775", "#53bdeb", "#ffd279", "#a5b337", "#ff72a1", "#7f66ff"];

export function senderColor(jid: string): string {
  let hash = 0;
  for (const char of jid) hash = (hash * 31 + char.charCodeAt(0)) | 0;
  return SENDER_COLORS[Math.abs(hash) % SENDER_COLORS.length];
}

/** A JID for a phone number typed with country code, or null. */
export function jidForNumber(input: string): string | null {
  const digits = input.replace(/\D/g, "");
  if (digits.length < 7 || digits.length > 15) return null;
  return `${digits}@s.whatsapp.net`;
}

const byTime = (a: ChatMessage, b: ChatMessage) => a.ts - b.ts || a.seq - b.seq;

/**
 * Merge a page into the loaded list, in time order. A row keeps its `seq`
 * when the store renames it (a confirmed send takes the server's id), so a
 * page entry replaces the loaded one with the same id or seq. A page of the
 * newest messages (`newest`) also covers its whole range: what the list held
 * there and the page lacks was removed from the store.
 */
export function mergeMessages(current: ChatMessage[], incoming: ChatMessage[], newest = false): ChatMessage[] {
  const ids = new Set(incoming.map((m) => m.id));
  const seqs = new Set(incoming.map((m) => m.seq));
  const oldest = incoming.reduce<ChatMessage | null>((min, m) => (min && byTime(min, m) <= 0 ? min : m), null);
  const kept = current.filter(
    (m) => !ids.has(m.id) && !seqs.has(m.seq) && !(newest && (!oldest || byTime(m, oldest) > 0)),
  );
  return [...kept, ...incoming].sort(byTime);
}

export function connectionText(c: Connection, t: Translate): string {
  switch (c.state) {
    case "online":
      return t("Connected");
    case "connecting":
      return t("Connecting…");
    case "pairing":
      return t("Waiting for WhatsApp to be linked");
    case "logged_out":
      return t("WhatsApp was unlinked from this instance");
    case "banned":
      return t("WhatsApp temporarily banned this number");
    case "offline":
      return c.reason || t("Offline");
    case "stopped":
      return c.reason || t("Not running");
  }
}
