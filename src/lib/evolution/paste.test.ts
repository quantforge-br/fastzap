import { describe, expect, it } from "vitest";

import { MAX_UPLOAD_BYTES, pastedFiles, pastedName } from "./paste";

const image = new File([new Uint8Array([1, 2, 3])], "image.png", { type: "image/png" });

function clipboard(parts: { files?: File[]; items?: (File | string)[]; text?: string }) {
  return {
    files: parts.files ?? [],
    items: (parts.items ?? []).map((item) => ({
      kind: typeof item === "string" ? "string" : "file",
      getAsFile: () => (typeof item === "string" ? null : item),
    })),
    getData: (format: string) => (format === "text/plain" ? (parts.text ?? "") : ""),
  };
}

describe("paste", () => {
  it("attaches a copied image", () => {
    expect(pastedFiles(clipboard({ files: [image] }))).toEqual([image]);
  });

  it("attaches every copied file", () => {
    const pdf = new File(["%PDF"], "a.pdf", { type: "application/pdf" });
    expect(pastedFiles(clipboard({ files: [image, pdf] }))).toEqual([image, pdf]);
  });

  it("reads the items when the file list is empty", () => {
    expect(pastedFiles(clipboard({ items: ["<img>", image] }))).toEqual([image]);
  });

  it("does not list a file twice when files and items both carry it", () => {
    expect(pastedFiles(clipboard({ files: [image], items: [image] }))).toEqual([image]);
  });

  it("leaves a paste with text to the composer", () => {
    expect(pastedFiles(clipboard({ files: [image], text: "A1\tB1" }))).toEqual([]);
    expect(pastedFiles(clipboard({ text: "hello" }))).toEqual([]);
  });

  it("ignores a paste without clipboard data", () => {
    expect(pastedFiles(null)).toEqual([]);
    expect(pastedFiles(clipboard({}))).toEqual([]);
  });

  it("keeps a name that has an extension", () => {
    expect(pastedName("image.png", "image/png")).toBe("image.png");
    expect(pastedName("Photo 1.JPG", "image/png")).toBe("Photo 1.JPG");
    expect(pastedName("/home/me/report.pdf", "application/pdf")).toBe("report.pdf");
    expect(pastedName("C:\\Users\\me\\a.webp", "")).toBe("a.webp");
  });

  it("names a clipboard image after its type", () => {
    expect(pastedName("", "image/png")).toBe("image.png");
    expect(pastedName("screenshot", "image/jpeg")).toBe("screenshot.jpg");
    expect(pastedName("shot.", "IMAGE/WEBP")).toBe("shot.webp");
    expect(pastedName(".hidden", "image/gif")).toBe(".hidden.gif");
  });

  it("falls back to a plain name for other types", () => {
    expect(pastedName("", "")).toBe("file");
    expect(pastedName("notes", "text/plain")).toBe("notes");
  });

  it("mirrors the backend upload limit", () => {
    expect(MAX_UPLOAD_BYTES).toBe(104_857_600);
  });
});
