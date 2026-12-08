// Pure helpers of the cards the Evolution Go chat draws for locations,
// contacts, polls and events.
import type { MessageDetails } from "$lib/ipc/generated/MessageDetails";
import type { PollOption } from "$lib/ipc/generated/PollOption";

export type LocationDetails = Extract<MessageDetails, { type: "location" }>;
export type ContactsDetails = Extract<MessageDetails, { type: "contacts" }>;
export type PollDetails = Extract<MessageDetails, { type: "poll" }>;
export type EventDetails = Extract<MessageDetails, { type: "event" }>;
export type InviteDetails = Extract<MessageDetails, { type: "invite" }>;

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
