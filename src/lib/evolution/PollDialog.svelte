<script lang="ts">
  import { onMount } from "svelte";

  import { t } from "$lib/i18n/index.svelte";

  import Icon from "./Icon.svelte";
  import { MAX_POLL_OPTION, MAX_POLL_QUESTION, pollFields, pollOptions, pollReady } from "./special";

  // Write a poll, as in WhatsApp Web: a question, its options and whether
  // several may be chosen.
  let {
    onsend,
    onclose,
  }: {
    onsend: (question: string, options: string[], multiple: boolean) => void;
    onclose: () => void;
  } = $props();

  let question = $state("");
  let drafts = $state(["", ""]);
  let multiple = $state(true);
  let first = $state<HTMLInputElement>();

  const ready = $derived(pollReady(question, drafts));

  onMount(() => first?.focus());

  function edit(index: number, value: string) {
    drafts = pollFields(drafts.map((draft, i) => (i === index ? value : draft)));
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (ready) onsend(question.trim(), pollOptions(drafts), multiple);
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    onclose();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="backdrop" role="dialog" aria-modal="true" aria-label={t("Create poll")} tabindex="-1" onkeydown={onKeydown}>
  <form class="panel" onsubmit={submit}>
    <header>
      <button type="button" class="icon" aria-label={t("Close")} onclick={onclose}><Icon name="close" /></button>
      <h2>{t("Create poll")}</h2>
    </header>
    <label>
      <span>{t("Question")}</span>
      <input bind:this={first} bind:value={question} maxlength={MAX_POLL_QUESTION} placeholder={t("Type your question")} />
    </label>
    <fieldset>
      <legend>{t("Options")}</legend>
      {#each drafts as draft, i (i)}
        <input
          value={draft}
          maxlength={MAX_POLL_OPTION}
          placeholder={t("Add option")}
          aria-label={t("Option {number}", { number: i + 1 })}
          oninput={(e) => edit(i, e.currentTarget.value)}
        />
      {/each}
    </fieldset>
    <label class="check">
      <input type="checkbox" bind:checked={multiple} />
      <span>{t("Allow multiple answers")}</span>
    </label>
    <footer>
      <button type="button" class="plain" onclick={onclose}>{t("Cancel")}</button>
      <button type="submit" class="send" disabled={!ready}><Icon name="send" size={20} />{t("Send")}</button>
    </footer>
  </form>
</div>

<style>
  .backdrop {
    position: absolute;
    z-index: 15;
    inset: 0;
    display: grid;
    place-items: center;
    padding: 16px;
    background: rgb(0 0 0 / 45%);
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 14px;
    width: min(420px, 100%);
    max-height: 100%;
    box-sizing: border-box;
    padding: 16px 20px 20px;
    overflow-y: auto;
    border-radius: 16px;
    background: var(--wa-menu);
    box-shadow: var(--wa-menu-shadow);
    color: var(--wa-text);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: -8px;
  }
  h2 {
    margin: 0;
    font-size: 18px;
    font-weight: 500;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: none;
    color: var(--wa-icon);
    cursor: pointer;
  }
  .icon:hover {
    background: var(--wa-active);
  }
  label,
  fieldset {
    display: grid;
    gap: 6px;
    margin: 0;
    padding: 0;
    border: 0;
  }
  label > span,
  legend {
    padding: 0;
    color: var(--wa-green);
    font-size: 13px;
    font-weight: 600;
  }
  legend {
    margin-bottom: 6px;
  }
  input:not([type="checkbox"]) {
    padding: 9px 12px;
    border: 0;
    border-bottom: 2px solid var(--wa-border);
    border-radius: 8px 8px 0 0;
    outline: 0;
    background: var(--wa-field);
    color: var(--wa-text);
    font: inherit;
    font-size: 15px;
  }
  input:not([type="checkbox"]):focus {
    border-bottom-color: var(--wa-green);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .check span {
    color: var(--wa-text);
    font-size: 14px;
    font-weight: 400;
  }
  .check input {
    width: 18px;
    height: 18px;
    accent-color: var(--wa-green);
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  footer button {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 9px 18px;
    border: 0;
    border-radius: 20px;
    font: inherit;
    font-size: 14px;
    cursor: pointer;
  }
  .plain {
    background: none;
    color: var(--wa-text);
  }
  .plain:hover {
    background: var(--wa-hover);
  }
  .send {
    background: var(--wa-green);
    color: var(--wa-on-green);
  }
  .send:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
