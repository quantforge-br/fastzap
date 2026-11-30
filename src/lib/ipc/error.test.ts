import { describe, expect, it } from "vitest";

import { errorMessage } from "./error";

describe("errorMessage", () => {
  it("reads the message of backend errors and Error objects", () => {
    expect(errorMessage({ message: "disk full" })).toBe("disk full");
    expect(errorMessage(new Error("boom"))).toBe("boom");
  });

  it("falls back to the value as text", () => {
    expect(errorMessage("plain")).toBe("plain");
    expect(errorMessage(null)).toBe("null");
    expect(errorMessage({ code: 1 })).toBe("[object Object]");
  });
});
