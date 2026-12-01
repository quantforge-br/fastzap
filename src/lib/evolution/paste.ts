/** The backend's upload limit (`MAX_UPLOAD` in `upload.rs`). */
export const MAX_UPLOAD_BYTES = 100 * 1024 * 1024;

const EXTENSIONS: Record<string, string> = {
  "image/png": "png",
  "image/jpeg": "jpg",
  "image/webp": "webp",
  "image/gif": "gif",
};

type PasteData = {
  files?: ArrayLike<File> | null;
  items?: ArrayLike<{ kind: string; getAsFile(): File | null }> | null;
  getData(format: string): string;
};

/**
 * The files a paste attaches: copied images and files. A paste that also
 * carries text stays a text paste, so a copied spreadsheet range, which comes
 * with a picture of itself, is not attached as an image.
 */
export function pastedFiles(data: PasteData | null): File[] {
  if (!data || data.getData("text/plain")) return [];
  const files = Array.from(data.files ?? []);
  if (files.length) return files;
  return Array.from(data.items ?? [])
    .filter((item) => item.kind === "file")
    .map((item) => item.getAsFile())
    .filter((file): file is File => !!file);
}

/**
 * The name a pasted file is sent with. The backend types the media by the
 * extension, so a nameless clipboard image gets the one of its MIME type.
 */
export function pastedName(name: string, type: string): string {
  const base = name.split(/[\\/]/).pop()?.trim() ?? "";
  const extension = EXTENSIONS[type.toLowerCase()];
  if (/[^.]\.[^.\s]+$/.test(base) || !extension) return base || "file";
  return `${base.replace(/\.+$/, "") || "image"}.${extension}`;
}

/** The content of `file` in base64, as `evo_send_pasted` takes it. */
export function fileBase64(file: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(reader.error ?? new Error("the file could not be read"));
    // A data URL: `data:<type>;base64,<content>`.
    reader.onload = () => resolve(String(reader.result).slice(String(reader.result).indexOf(",") + 1));
    reader.readAsDataURL(file);
  });
}
