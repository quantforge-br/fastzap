import { describe, expect, it } from "vitest";

import { finishPatch, stepsFor, type Draft } from "./draft";

const draft: Draft = {
  whatsapp_web_enabled: true,
  interface_language: "system",
  theme: "auto",
  notifications: { enabled: true, show_photo: true, show_name: true, show_message: true, sound: true },
  tray_icon: true,
  notification_counter: true,
  quit_on_close: false,
  confirm_on_close: false,
  start_system: false,
  start_background: false,
  download_path: "",
  spellcheck: true,
  auto_grant: { microphone: false, camera: true, camera_microphone: false, screen_contents: false, screen_contents_audio: false },
};

describe("onboarding finish", () => {
  it("completes onboarding and keeps the choices", () => {
    const patch = finishPatch(draft) as Record<string, Record<string, unknown>>;
    expect(patch.onboarding).toEqual({ completed: true });
    expect(patch.system.quit_on_close).toBe(false);
    expect(patch.system.whatsapp_web_enabled).toBe(true);
    expect((patch.permissions.auto_grant as Record<string, boolean>).camera).toBe(true);
  });

  it("quits on close without a tray icon", () => {
    const patch = finishPatch({ ...draft, tray_icon: false }) as Record<string, Record<string, unknown>>;
    expect(patch.system.quit_on_close).toBe(true);
  });

  it("saves the choice to turn WhatsApp Web off", () => {
    const patch = finishPatch({ ...draft, whatsapp_web_enabled: false }) as Record<string, Record<string, unknown>>;
    expect(patch.system.whatsapp_web_enabled).toBe(false);
  });
});

describe("onboarding steps", () => {
  const ids = (whatsapp_web_enabled: boolean) => stepsFor({ whatsapp_web_enabled }).map((step) => step.id);

  it("asks for the account modes right after the basics", () => {
    expect(ids(true).slice(0, 2)).toEqual(["basics", "accounts"]);
    expect(ids(true)).toContain("permissions");
  });

  it("skips the WhatsApp Web permissions while that mode is off", () => {
    expect(ids(false)).not.toContain("permissions");
    expect(ids(false).at(-1)).toBe("finish");
  });
});
