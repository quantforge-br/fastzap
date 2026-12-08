import { describe, expect, it } from "vitest";

import type { ChatMessage } from "$lib/ipc";

import {
  dayLabel,
  jidForNumber,
  linkParts,
  listPreview,
  listTime,
  mergeMessages,
  previewText,
  senderColor,
  startsDay,
  startsGroup,
  statusIcon,
  statusLabel,
  textParts,
} from "./format";

const t = (s: string) => s;

function message(id: string, ts: number, seq: number): ChatMessage {
  return {
    seq,
    id,
    chat: "1@s.whatsapp.net",
    sender: "",
    sender_name: "",
    from_me: false,
    ts,
    kind: "text",
    body: id,
    file_name: "",
    mime: "",
    buttons: [],
    details: null,
    forwarded: 0,
    mentions: [],
    quote: null,
    status: "sent",
    edited: false,
    revoked: false,
    reactions: [],
    seconds: 0,
    waveform: [],
    voice: false,
  };
}

describe("evolution chat formatting", () => {
  it("previews media with labels", () => {
    expect(previewText("text", "hi", t)).toBe("hi");
    expect(previewText("image", "", t)).toBe("Photo");
    expect(previewText("document", "cv.pdf", t)).toBe("Document: cv.pdf");
    expect(statusIcon("read")).toBe("checks");
    expect(statusIcon("failed")).toBe("alert");
  });

  it("previews audios in the chat list by their duration", () => {
    expect(listPreview("audio", "", 17, t)).toBe("0:17");
    expect(listPreview("audio", "", 0, t)).toBe("Audio");
    expect(listPreview("image", "", 0, t)).toBe("Photo");
    expect(listPreview("image", "beach", 0, t)).toBe("beach");
  });

  it("formats times relative to today", () => {
    const now = new Date(2026, 0, 2, 12, 0);
    const today = Math.floor(new Date(2026, 0, 2, 9, 5).getTime() / 1000);
    const before = Math.floor(new Date(2025, 11, 30, 9, 5).getTime() / 1000);
    expect(listTime(today, "en-GB", now)).toBe("09:05");
    expect(listTime(before, "en-GB", now)).toBe("30/12/25");
    expect(listTime(0, "en-GB", now)).toBe("");
  });

  it("builds JIDs from numbers", () => {
    expect(jidForNumber("+55 (11) 99999-9999")).toBe("5511999999999@s.whatsapp.net");
    expect(jidForNumber("123")).toBeNull();
  });

  it("merges pages without duplicates and splits days", () => {
    const merged = mergeMessages([message("b", 20, 2)], [message("a", 10, 1), message("b", 20, 2)]);
    expect(merged.map((m) => m.id)).toEqual(["a", "b"]);
    expect(startsDay(undefined, merged[0])).toBe(true);
    expect(startsDay(merged[0], merged[1])).toBe(false);
  });

  it("replaces a confirmed send renamed or removed by the store", () => {
    const pending = message("local", 30, 3);
    // Renamed in place: same seq, the server's id.
    const renamed = mergeMessages([message("a", 10, 1), pending], [message("a", 10, 1), message("server", 30, 3)], true);
    expect(renamed.map((m) => m.id)).toEqual(["a", "server"]);
    // Dropped for the server's own row, which came first.
    const echoed = mergeMessages([message("a", 10, 1), pending], [message("a", 10, 1), message("server", 31, 4)], true);
    expect(echoed.map((m) => m.id)).toEqual(["a", "server"]);
    // Older pages leave the rest of the list alone.
    const older = mergeMessages([message("b", 20, 2), pending], [message("a", 10, 1)]);
    expect(older.map((m) => m.id)).toEqual(["a", "b", "local"]);
    // The newest page keeps what is older than its range.
    const kept = mergeMessages([message("a", 10, 1), message("b", 20, 2)], [message("server", 31, 4)], true);
    expect(kept.map((m) => m.id)).toEqual(["a", "b", "server"]);
  });

  it("labels days relative to today", () => {
    const now = new Date(2026, 10, 4, 12, 0);
    const at = (d: number) => Math.floor(new Date(2026, 10, d, 9, 0).getTime() / 1000);
    expect(dayLabel(at(4), "en-GB", t, now)).toBe("Today");
    expect(dayLabel(at(3), "en-GB", t, now)).toBe("Yesterday");
    expect(dayLabel(at(1), "en-GB", t, now)).toBe("Sunday");
    expect(dayLabel(at(28 - 31), "en-GB", t, now)).toBe("28/10/2026");
  });

  it("groups bubbles by sender", () => {
    const a = { ...message("a", 10, 1), sender: "x" };
    const b = { ...message("b", 11, 2), sender: "x" };
    const c = { ...message("c", 12, 3), sender: "y" };
    const d = { ...message("d", 13, 4), from_me: true };
    expect(startsGroup(undefined, a)).toBe(true);
    expect(startsGroup(a, b)).toBe(false);
    expect(startsGroup(b, c)).toBe(true);
    expect(startsGroup(c, d)).toBe(true);
  });

  it("finds links without trailing punctuation", () => {
    expect(linkParts("see https://a.b/c?d=1, ok")).toEqual([
      { text: "see " },
      { text: "https://a.b/c?d=1", url: "https://a.b/c?d=1" },
      { text: ", ok" },
    ]);
    expect(linkParts("plain")).toEqual([{ text: "plain" }]);
    expect(linkParts("visit www.example.com.")).toEqual([
      { text: "visit " },
      { text: "www.example.com", url: "https://www.example.com" },
      { text: "." },
    ]);
    expect(senderColor("1@s.whatsapp.net")).toBe(senderColor("1@s.whatsapp.net"));
  });

  it("formats text with WhatsApp's marks", () => {
    expect(textParts("plain text")).toEqual([{ text: "plain text" }]);
    expect(textParts("a *bold* b _it_ c ~no~ d `x*y`")).toEqual([
      { text: "a " },
      { text: "bold", bold: true },
      { text: " b " },
      { text: "it", italic: true },
      { text: " c " },
      { text: "no", strike: true },
      { text: " d " },
      { text: "x*y", code: true },
    ]);
    // Marks nest, and reach to the punctuation around them.
    expect(textParts("(*_both_ and bold*)!")).toEqual([
      { text: "(" },
      { text: "both", bold: true, italic: true },
      { text: " and bold", bold: true },
      { text: ")!" },
    ]);
    expect(textParts("```\nlet a = *1*;\n```")).toEqual([{ text: "let a = *1*;", code: true, block: true }]);
  });

  it("leaves marks that format nothing as they are", () => {
    for (const text of [
      "2 * 3 * 4",
      "snake_case_name and a_b",
      "*not closed",
      "* spaced *",
      "word*inside*word",
      "*line\nbreak*",
      "**",
      "a ``` b",
      "5*4=20 and 3*2=6",
    ]) {
      expect(textParts(text)).toEqual([{ text }]);
    }
  });

  it("keeps links whole inside formatted text", () => {
    expect(textParts("*see https://a.b/x_y_z now*")).toEqual([
      { text: "see ", bold: true },
      { text: "https://a.b/x_y_z", url: "https://a.b/x_y_z", bold: true },
      { text: " now", bold: true },
    ]);
    expect(textParts("https://a.b/_x_ and _y_")).toEqual([
      { text: "https://a.b/_x_", url: "https://a.b/_x_" },
      { text: " and " },
      { text: "y", italic: true },
    ]);
  });

  it("names the people a text mentions", () => {
    const mentions = [
      { jid: "5521977776666@s.whatsapp.net", name: "Bia" },
      { jid: "77@lid", name: "+5511" },
    ];
    expect(textParts("oi @5521977776666, *@77* e @123", mentions)).toEqual([
      { text: "oi " },
      { text: "@Bia", mention: "5521977776666@s.whatsapp.net" },
      { text: ", " },
      { text: "@+5511", mention: "77@lid", bold: true },
      { text: " e @123" },
    ]);
    expect(textParts("oi @5521977776666")).toEqual([{ text: "oi @5521977776666" }]);
  });

  it("names the delivery states", () => {
    expect((["pending", "unknown", "failed", "sent", "delivered", "read"] as const).map((s) => statusLabel(s, t))).toEqual([
      "Sending",
      "Not confirmed",
      "Not sent",
      "Sent",
      "Delivered",
      "Read",
    ]);
  });
});
