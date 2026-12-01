// Pages that only configure WhatsApp Web are hidden while that mode is off.
export function pagesFor<T extends { webOnly?: boolean }>(pages: T[], whatsappWeb: boolean): T[] {
  return whatsappWeb ? pages : pages.filter((page) => !page.webOnly);
}
