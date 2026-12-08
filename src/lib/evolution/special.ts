// Pure helpers of the cards the Evolution Go chat draws for locations,
// contacts, polls and events.
import type { Contact } from "$lib/ipc/generated/Contact";
import type { MessageDetails } from "$lib/ipc/generated/MessageDetails";
import type { PollOption } from "$lib/ipc/generated/PollOption";

export type LocationDetails = Extract<MessageDetails, { type: "location" }>;
export type ContactsDetails = Extract<MessageDetails, { type: "contacts" }>;
export type PollDetails = Extract<MessageDetails, { type: "poll" }>;
export type EventDetails = Extract<MessageDetails, { type: "event" }>;
export type InviteDetails = Extract<MessageDetails, { type: "invite" }>;

/** WhatsApp's limits for a poll; the backend checks them again. */
export const MAX_POLL_OPTIONS = 12;
export const MAX_POLL_QUESTION = 255;
export const MAX_POLL_OPTION = 100;

/** Contacts of a card shown before "View all". */
export const CONTACTS_SHOWN = 3;

/** The map page of a place, as WhatsApp Web opens it. */
export function mapsUrl(latitude: number, longitude: number): string {
  return `https://maps.google.com/maps?q=${latitude}%2C${longitude}&z=17`;
}

/** Coordinates as text, for a place without a name. */
export function coordinates(latitude: number, longitude: number): string {
  return `${latitude.toFixed(5)}, ${longitude.toFixed(5)}`;
}

/** The options we voted for. */
export function ownVote(options: PollOption[]): string[] {
  return options.filter((o) => o.mine).map((o) => o.name);
}

/**
 * The vote after choosing `name`: a poll with a single answer swaps it, and
 * choosing an option again takes the vote back.
 */
export function toggleVote(selected: string[], name: string, multiple: boolean): string[] {
  if (selected.includes(name)) return selected.filter((option) => option !== name);
  return multiple ? [...selected, name] : [name];
}

/** Width of an option's bar, 0–100: the option ahead fills it, as in WhatsApp. */
export function voteShare(votes: number, options: { votes: number }[]): number {
  const most = Math.max(0, ...options.map((o) => o.votes));
  return most > 0 ? Math.round((Math.max(0, votes) / most) * 100) : 0;
}

/** The options of a poll being written: trimmed, without blanks or repeats. */
export function pollOptions(drafts: string[]): string[] {
  const options: string[] = [];
  for (const draft of drafts) {
    const option = draft.trim().replace(/\s+/g, " ");
    if (option && !options.includes(option)) options.push(option);
  }
  return options;
}

/** Whether a poll being written can be sent. */
export function pollReady(question: string, drafts: string[]): boolean {
  const options = pollOptions(drafts);
  return (
    question.trim().length > 0 &&
    question.trim().length <= MAX_POLL_QUESTION &&
    options.length >= 2 &&
    options.length <= MAX_POLL_OPTIONS &&
    options.every((option) => option.length <= MAX_POLL_OPTION)
  );
}

/**
 * The option fields of a poll being written: at least two, with a single
 * blank one at the end to type the next option in, up to the limit.
 */
export function pollFields(drafts: string[]): string[] {
  const filled = drafts.filter((draft, i) => draft.trim() || i < 2 || i < drafts.length - 1);
  const last = filled[filled.length - 1] ?? "";
  if (last.trim() && filled.length < MAX_POLL_OPTIONS) return [...filled, ""];
  return filled;
}

/** The phone number of a phone JID, as `+5511…`. */
export function jidNumber(jid: string): string {
  const user = jid.split("@")[0].split(":")[0];
  return /^\d+$/.test(user) ? `+${user}` : user;
}

/** Contacts whose name or number contains the search. */
export function matchContacts(contacts: Contact[], search: string): Contact[] {
  const query = search.trim().toLowerCase();
  if (!query) return contacts;
  const digits = query.replace(/\D/g, "");
  return contacts.filter(
    (c) => c.name.toLowerCase().includes(query) || (digits.length > 0 && c.jid.split("@")[0].includes(digits)),
  );
}

function sameDay(a: Date, b: Date): boolean {
  return a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
}

/** When an event happens: its day and time, and when it ends if it says. */
export function eventWhen(starts: number, ends: number, locale: string): string {
  if (!starts) return "";
  const start = new Date(starts * 1000);
  const day: Intl.DateTimeFormatOptions = { weekday: "short", day: "numeric", month: "short", year: "numeric" };
  const time: Intl.DateTimeFormatOptions = { hour: "2-digit", minute: "2-digit" };
  const from = `${start.toLocaleDateString(locale, day)}, ${start.toLocaleTimeString(locale, time)}`;
  if (ends <= starts) return from;
  const end = new Date(ends * 1000);
  const until = sameDay(start, end)
    ? end.toLocaleTimeString(locale, time)
    : `${end.toLocaleDateString(locale, day)}, ${end.toLocaleTimeString(locale, time)}`;
  return `${from} – ${until}`;
}
