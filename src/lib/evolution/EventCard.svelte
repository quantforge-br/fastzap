<script lang="ts">
  import { t, uiLocale } from "$lib/i18n/index.svelte";

  import Icon from "./Icon.svelte";
  import { eventWhen, type EventDetails } from "./special";

  // A group event: its name, when and where it happens. Answering the
  // invitation is the phone's.
  let {
    name,
    event,
    onopen,
  }: {
    name: string;
    event: EventDetails;
    onopen: (e: MouseEvent, url: string) => void;
  } = $props();

  const when = $derived(eventWhen(event.starts, event.ends, uiLocale()));
</script>

<div class="event" class:canceled={event.canceled}>
  <span class="badge"><Icon name="event" size={26} /></span>
  <div class="lines">
    <strong>{name || t("Event")}</strong>
    {#if event.canceled}<span class="state">{t("Canceled")}</span>{/if}
    {#if when}<span>{when}</span>{/if}
    {#if event.place}<span class="place"><Icon name="location" size={14} />{event.place}</span>{/if}
    {#if event.description}<p>{event.description}</p>{/if}
  </div>
</div>
{#if event.call && !event.canceled}
  <a class="call" href={event.call} onclick={(e) => onopen(e, event.call)}>
    <Icon name="external" size={18} />{t("Join call")}
  </a>
{/if}

<style>
  .event {
    display: flex;
    gap: 10px;
    width: 300px;
    max-width: 100%;
    box-sizing: border-box;
    padding: 10px;
    border-radius: 6px;
    background: var(--wa-quote-bg);
  }
  .badge {
    display: grid;
    flex: none;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 50%;
    background: var(--wa-green);
    color: var(--wa-on-green);
  }
  .canceled .badge {
    background: var(--wa-secondary);
  }
  .lines {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    color: var(--wa-secondary);
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  .lines strong {
    color: var(--wa-text);
    font-size: 15px;
    font-weight: 500;
  }
  .canceled strong {
    text-decoration: line-through;
  }
  .state {
    color: var(--wa-danger);
    font-weight: 600;
  }
  .place {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  p {
    margin: 4px 0 0;
    color: var(--wa-text);
    white-space: pre-wrap;
  }
  .call {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    margin-top: 6px;
    padding: 9px 8px 4px;
    border-top: 1px solid var(--wa-border);
    color: var(--wa-tick-read);
    font-size: 14px;
    text-decoration: none;
  }
  .call:hover {
    text-decoration: underline;
  }
</style>
