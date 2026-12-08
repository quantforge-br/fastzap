import { describe, expect, it } from "vitest";

import {
  coordinates,
  eventWhen,
  jidNumber,
  mapsUrl,
  matchContacts,
  MAX_POLL_OPTIONS,
  ownVote,
  pollFields,
  pollOptions,
  pollReady,
  toggleVote,
  voteShare,
} from "./special";

const option = (name: string, votes = 0, mine = false) => ({ name, votes, mine, voters: [] });

describe("special", () => {
  it("links a place to its map", () => {
    expect(mapsUrl(-23.5505, -46.6333)).toBe("https://maps.google.com/maps?q=-23.5505%2C-46.6333&z=17");
    expect(coordinates(-23.55052, 46.6)).toBe("-23.55052, 46.60000");
  });

  it("swaps the answer of a single choice poll and toggles the others", () => {
    expect(toggleVote([], "Yes", false)).toEqual(["Yes"]);
    expect(toggleVote(["Yes"], "No", false)).toEqual(["No"]);
    expect(toggleVote(["Yes"], "No", true)).toEqual(["Yes", "No"]);
    // Choosing an option again takes the vote back.
    expect(toggleVote(["Yes"], "Yes", false)).toEqual([]);
    expect(toggleVote(["Yes", "No"], "Yes", true)).toEqual(["No"]);
    expect(ownVote([option("Yes", 2, true), option("No", 1)])).toEqual(["Yes"]);
  });

  it("fills the bar of the option ahead", () => {
    const options = [option("Yes", 4), option("No", 1), option("Maybe")];
    expect(options.map((o) => voteShare(o.votes, options))).toEqual([100, 25, 0]);
    expect(voteShare(0, [option("Yes"), option("No")])).toBe(0);
    expect(voteShare(1, [])).toBe(0);
  });

  it("mirrors the backend rules for a poll being written", () => {
    expect(pollOptions([" Yes ", "", "No", "Yes", "a  b"])).toEqual(["Yes", "No", "a b"]);
    expect(pollReady("Lunch?", ["Yes", "No"])).toBe(true);
    expect(pollReady(" ", ["Yes", "No"])).toBe(false);
    expect(pollReady("Lunch?", ["Yes", " yes ", ""])).toBe(true);
    expect(pollReady("Lunch?", ["Yes", "Yes "])).toBe(false);
    expect(pollReady("q".repeat(256), ["Yes", "No"])).toBe(false);
    expect(pollReady("Lunch?", ["Yes", "o".repeat(101)])).toBe(false);
    const many = Array.from({ length: MAX_POLL_OPTIONS + 1 }, (_, i) => String(i));
    expect(pollReady("Lunch?", many)).toBe(false);
    expect(pollReady("Lunch?", many.slice(1))).toBe(true);
  });

  it("keeps one blank option field to type in", () => {
    expect(pollFields(["", ""])).toEqual(["", ""]);
    expect(pollFields(["Yes", ""])).toEqual(["Yes", ""]);
    expect(pollFields(["Yes", "No"])).toEqual(["Yes", "No", ""]);
    // A field cleared in the middle stays where it is; a second blank at the
    // end goes away.
    expect(pollFields(["Yes", "", "No", ""])).toEqual(["Yes", "", "No", ""]);
    expect(pollFields(["Yes", "No", "", "Maybe", ""])).toEqual(["Yes", "No", "", "Maybe", ""]);
    expect(pollFields(["Yes", "No", "", ""])).toEqual(["Yes", "No", ""]);
    const full = Array.from({ length: MAX_POLL_OPTIONS }, (_, i) => String(i));
    expect(pollFields(full)).toEqual(full);
  });

  it("finds contacts by name or number", () => {
    const contacts = [
      { jid: "5511988887777@s.whatsapp.net", name: "Ana Silva" },
      { jid: "5521977776666@s.whatsapp.net", name: "Bia" },
    ];
    expect(matchContacts(contacts, "")).toEqual(contacts);
    expect(matchContacts(contacts, " silva ")).toEqual([contacts[0]]);
    expect(matchContacts(contacts, "(21) 9777")).toEqual([contacts[1]]);
    expect(matchContacts(contacts, "zé")).toEqual([]);
    expect(jidNumber("5511988887777@s.whatsapp.net")).toBe("+5511988887777");
    expect(jidNumber("5511988887777:3@s.whatsapp.net")).toBe("+5511988887777");
    expect(jidNumber("abc@lid")).toBe("abc");
  });

  it("says when an event starts and ends", () => {
    const at = (iso: string) => new Date(iso).getTime() / 1000;
    const start = at("2026-01-02T15:00:00");
    expect(eventWhen(0, 0, "en-GB")).toBe("");
    // The wording of dates varies with the ICU data, the times do not.
    expect(eventWhen(start, 0, "en-GB")).toMatch(/2026\D+15:00$/);
    expect(eventWhen(start, at("2026-01-02T17:30:00"), "en-GB")).toMatch(/2026\D+15:00 – 17:30$/);
    expect(eventWhen(start, at("2026-01-03T01:00:00"), "en-GB")).toMatch(/15:00 – \D*3 Jan 2026\D+01:00$/);
    // An end before the start is ignored.
    expect(eventWhen(start, start - 60, "en-GB")).toMatch(/2026\D+15:00$/);
  });
});
