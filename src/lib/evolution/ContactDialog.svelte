<script lang="ts">
  import { onMount } from "svelte";

  import { t, tn } from "$lib/i18n/index.svelte";
  import { errorMessage, evolution, type Contact } from "$lib/ipc";

  import Avatar from "./Avatar.svelte";
  import Icon from "./Icon.svelte";
  import { jidNumber, matchContacts } from "./special";

  // Choose contacts of the phone's address book to share, as in WhatsApp Web.
  let {
    accountId,
    onsend,
    onclose,
  }: {
    accountId: number;
    onsend: (contacts: Contact[]) => void;
    onclose: () => void;
  } = $props();

  let contacts = $state<Contact[] | null>(null);
  let failure = $state("");
  let search = $state("");
  let chosen = $state<Contact[]>([]);
  let field = $state<HTMLInputElement>();

  const listed = $derived(matchContacts(contacts ?? [], search));

  onMount(() => {
    field?.focus();
    evolution
      .contacts(accountId)
      .then((list) => (contacts = list))
      .catch((e) => {
        contacts = [];
        failure = errorMessage(e);
      });
  });

  function toggle(contact: Contact) {
    chosen = chosen.some((c) => c.jid === contact.jid)
      ? chosen.filter((c) => c.jid !== contact.jid)
      : [...chosen, contact];
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    onclose();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="backdrop" role="dialog" aria-modal="true" aria-label={t("Send contacts")} tabindex="-1" onkeydown={onKeydown}>
  <div class="panel">
    <header>
      <button class="icon" aria-label={t("Close")} onclick={onclose}><Icon name="close" /></button>
      <h2>{t("Send contacts")}</h2>
    </header>
    <label class="search">
      <Icon name="search" size={20} />
      <input bind:this={field} bind:value={search} placeholder={t("Search name or number")} aria-label={t("Search name or number")} />
    </label>
    {#if failure}<p class="note error" role="alert">{failure}</p>{/if}
    <ul aria-label={t("Contacts")}>
      {#each listed as contact (contact.jid)}
        {@const on = chosen.some((c) => c.jid === contact.jid)}
        <li>
          <button role="checkbox" aria-checked={on} onclick={() => toggle(contact)}>
            <span class="mark" class:on>{#if on}<Icon name="check" size={14} />{/if}</span>
            <Avatar size={40} />
            <span class="lines">
              <strong>{contact.name}</strong>
              <span>{jidNumber(contact.jid)}</span>
            </span>
          </button>
        </li>
      {:else}
        <li class="note">
          {#if contacts === null}
            {t("Loading contacts…")}
          {:else if contacts.length === 0}
            {t("No contacts yet. Use \"Refresh contacts\" in the chat list menu.")}
          {:else}
            {t("No contacts found.")}
          {/if}
        </li>
      {/each}
    </ul>
    <footer>
      <span class="count">{chosen.length ? tn("{count} selected", "{count} selected", chosen.length) : ""}</span>
      <button class="plain" onclick={onclose}>{t("Cancel")}</button>
      <button class="send" disabled={!chosen.length} onclick={() => onsend(chosen)}>
        <Icon name="send" size={20} />{t("Send")}
      </button>
    </footer>
  </div>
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
    gap: 10px;
    width: min(420px, 100%);
    height: min(560px, 100%);
    box-sizing: border-box;
    padding: 16px 20px 20px;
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
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
    border-radius: 20px;
    background: var(--wa-field);
    color: var(--wa-secondary);
  }
  .search input {
    flex: 1;
    min-width: 0;
    padding: 9px 0;
    border: 0;
    outline: 0;
    background: none;
    color: var(--wa-text);
    font: inherit;
    font-size: 15px;
  }
  ul {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  li button {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 8px 6px;
    border: 0;
    border-radius: 8px;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  li button:hover {
    background: var(--wa-hover);
  }
  .mark {
    display: grid;
    flex: none;
    place-items: center;
    width: 18px;
    height: 18px;
    box-sizing: border-box;
    border: 2px solid var(--wa-secondary);
    border-radius: 4px;
    color: var(--wa-on-green);
  }
  .mark.on {
    border-color: var(--wa-green);
    background: var(--wa-green);
  }
  .lines {
    display: flex;
    flex-direction: column;
    min-width: 0;
    color: var(--wa-secondary);
    font-size: 13px;
  }
  .lines strong {
    overflow: hidden;
    color: var(--wa-text);
    font-size: 15px;
    font-weight: 400;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .note {
    margin: 0;
    padding: 16px 6px;
    color: var(--wa-secondary);
    font-size: 14px;
    text-align: center;
  }
  .note.error {
    padding: 0 6px;
    color: var(--wa-danger);
  }
  footer {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .count {
    flex: 1;
    color: var(--wa-secondary);
    font-size: 13px;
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
