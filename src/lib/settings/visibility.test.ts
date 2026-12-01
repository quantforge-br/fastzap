import { describe, expect, it } from "vitest";

import { pagesFor } from "./visibility";

const pages = [{ id: "accounts" }, { id: "permissions", webOnly: true }, { id: "about" }];

describe("settings page visibility", () => {
  it("shows every page while WhatsApp Web is on", () => {
    expect(pagesFor(pages, true)).toEqual(pages);
  });

  it("hides the WhatsApp Web pages while that mode is off", () => {
    expect(pagesFor(pages, false).map((page) => page.id)).toEqual(["accounts", "about"]);
  });
});
