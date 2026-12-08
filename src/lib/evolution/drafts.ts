// Text typed in a chat and not sent yet. Kept per account and chat while the
// app runs, so switching chats or accounts does not lose it.
const drafts = new Map<string, string>();

const key = (accountId: number, chat: string) => `${accountId}\n${chat}`;

export function draftOf(accountId: number, chat: string): string {
  return drafts.get(key(accountId, chat)) ?? "";
}

/** Keep `text` as the chat's draft; blank text forgets it. */
export function saveDraft(accountId: number, chat: string, text: string) {
  if (text.trim()) drafts.set(key(accountId, chat), text);
  else drafts.delete(key(accountId, chat));
}
