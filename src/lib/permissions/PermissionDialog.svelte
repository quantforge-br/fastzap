<script lang="ts">
  // ZapZap's permission question; "No" is the default and is not remembered.
  import ConfirmDialog from "$lib/components/ConfirmDialog.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { permissions, type PermissionPrompt } from "$lib/ipc";

  let { prompt, ondone }: { prompt: PermissionPrompt; ondone: () => void } = $props();

  const WHAT: Record<PermissionPrompt["feature"], string> = {
    microphone: "your microphone",
    camera: "your camera",
    camera_microphone: "your camera and microphone",
    location: "your location",
    screen_contents: "your screen contents",
    screen_contents_audio: "your screen contents and audio",
    mouse_lock: "mouse lock",
  };

  let answered = false;

  // The queue moves on even when the answer fails, so one broken prompt does
  // not hide the next ones.
  async function answer(allow: boolean) {
    if (answered) return;
    answered = true;
    try {
      await permissions.answer(prompt.id, allow);
    } catch (e) {
      console.warn("permission answer failed", e);
    } finally {
      ondone();
    }
  }
</script>

<ConfirmDialog
  title={t("Permission request")}
  message={t("WhatsApp Web is requesting access to {}.\n\nAllow?").replace("{}", t(WHAT[prompt.feature]))}
  confirmLabel={t("Yes")}
  cancelLabel={t("No")}
  onconfirm={() => answer(true)}
  oncancel={() => answer(false)}
/>
