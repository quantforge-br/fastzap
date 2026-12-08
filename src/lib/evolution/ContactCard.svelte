<script lang="ts">
  import { untrack } from "svelte";

  import { t, tn } from "$lib/i18n/index.svelte";
  import { evolution } from "$lib/ipc";

  import Avatar from "./Avatar.svelte";
  import Icon from "./Icon.svelte";
  import { CONTACTS_SHOWN, type ContactsDetails } from "./special";

  // Shared contacts, as WhatsApp Web shows them: photo, name, numbers and a
  // button that opens the chat with the contact.
  let {
    accountId,
    card,
    onmessage,
    oncopy,
  }: {
    accountId: number;
    card: ContactsDetails;
    /** Open the chat with this JID. */
    onmessage: (jid: string) => void;
    oncopy: (text: string) => void;
  } = $props();

  let all = $state(false);
  let photos = $state<Record<string, string | null>>({});

  const shown = $derived(all ? card.contacts : card.contacts.slice(0, CONTACTS_SHOWN));
  const chatOf = (contact: ContactsDetails["contacts"][number]) => contact.phones.find((p) => p.jid)?.jid ?? "";

  // Once per contact on WhatsApp.
  $effect(() => {
    const jids = shown.map(chatOf).filter(Boolean);
    untrack(() => {
      for (const jid of jids) {
        if (jid in photos) continue;
        photos[jid] = null;
        evolution
          .avatar(accountId, jid)
          .then((url) => (photos[jid] = url))
          .catch(() => {});
      }
    });
  });
</script>

<div class="contacts">
  {#each shown as contact, i (i)}
    {@const jid = chatOf(contact)}
    <div class="contact">
      <div class="who">
        <Avatar url={jid ? (photos[jid] ?? null) : null} size={44} />
        <div class="lines">
          <strong>{contact.name || contact.phones[0]?.number || t("Contact")}</strong>
          {#if contact.organization}<span>{contact.organization}</span>{/if}
          {#each contact.phones as phone (phone.number)}<span>{phone.number}</span>{/each}
        </div>
      </div>
      {#if contact.phones.length}
        <div class="actions">
          {#if jid}
            <button onclick={() => onmessage(jid)}><Icon name="chat" size={18} />{t("Message")}</button>
          {/if}
          <button onclick={() => oncopy(contact.phones[0].number)}><Icon name="copy" size={18} />{t("Copy number")}</button>
        </div>
      {/if}
    </div>
  {/each}
  {#if card.contacts.length > CONTACTS_SHOWN && !all}
    <button class="all" onclick={() => (all = true)}>
      {tn("View all {count} contact", "View all {count} contacts", card.contacts.length)}
    </button>
  {/if}
</div>

<style>
  .contacts {
    display: grid;
    gap: 6px;
    width: 300px;
    max-width: 100%;
  }
  .contact {
    overflow: hidden;
    border-radius: 6px;
    background: var(--wa-quote-bg);
  }
  .who {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px;
  }
  .lines {
    display: flex;
    flex-direction: column;
    gap: 1px;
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
  .actions {
    display: flex;
    border-top: 1px solid var(--wa-border);
  }
  .actions button,
  .all {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 9px 6px;
    border: 0;
    background: none;
    color: var(--wa-tick-read);
    font: inherit;
    font-size: 14px;
    cursor: pointer;
  }
  .actions button + button {
    border-left: 1px solid var(--wa-border);
  }
  .actions button:hover,
  .all:hover {
    background: var(--wa-hover);
  }
  .all {
    border-radius: 6px;
    background: var(--wa-quote-bg);
  }
</style>
