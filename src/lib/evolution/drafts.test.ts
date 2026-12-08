import { describe, expect, it } from "vitest";

import { draftOf, saveDraft } from "./drafts";

describe("drafts", () => {
  it("keeps a draft per account and chat", () => {
    saveDraft(1, "a@s.whatsapp.net", "hello ");
    saveDraft(2, "a@s.whatsapp.net", "other account");
    expect(draftOf(1, "a@s.whatsapp.net")).toBe("hello ");
    expect(draftOf(2, "a@s.whatsapp.net")).toBe("other account");
    expect(draftOf(1, "b@s.whatsapp.net")).toBe("");
  });

  it("forgets a draft left blank", () => {
    saveDraft(1, "a@s.whatsapp.net", "hello");
    saveDraft(1, "a@s.whatsapp.net", "  \n");
    expect(draftOf(1, "a@s.whatsapp.net")).toBe("");
  });
});
