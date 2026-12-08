import { describe, expect, it } from "vitest";

import { coordinates, eventWhen, mapsUrl, ownVote, toggleVote, voteShare } from "./special";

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
