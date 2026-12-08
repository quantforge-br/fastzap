<script lang="ts">
  import { t, tn } from "$lib/i18n/index.svelte";

  import Icon from "./Icon.svelte";
  import { ownVote, toggleVote, voteShare, type PollDetails } from "./special";

  // A poll as WhatsApp Web shows it: options to vote on, each with its count
  // and bar, and who voted for what.
  let {
    question,
    poll,
    disabled = false,
    onvote,
  }: {
    question: string;
    poll: PollDetails;
    /** Offline, or a poll not sent yet. */
    disabled?: boolean;
    /** Send our vote: every option chosen, none to take it back. */
    onvote: (options: string[]) => Promise<void>;
  } = $props();

  // Our vote from the click until the stored one arrives.
  let optimistic = $state<string[] | null>(null);
  let busy = $state(false);
  let showVotes = $state(false);

  const chosen = $derived(optimistic ?? ownVote(poll.options));

  // A new copy of the poll carries the stored vote.
  $effect(() => {
    void poll;
    optimistic = null;
  });

  async function choose(name: string) {
    if (busy || disabled) return;
    busy = true;
    optimistic = toggleVote(chosen, name, poll.multiple);
    try {
      await onvote(optimistic);
    } catch {
      optimistic = null;
    } finally {
      busy = false;
    }
  }
</script>

<div class="poll">
  <strong class="question">{question}</strong>
  <span class="hint">{poll.multiple ? t("Select one or more") : t("Select one")}</span>
  <div class="options" role={poll.multiple ? "group" : "radiogroup"} aria-label={question}>
    {#each poll.options as option (option.name)}
      {@const on = chosen.includes(option.name)}
      <button
        class="option"
        role={poll.multiple ? "checkbox" : "radio"}
        aria-checked={on}
        disabled={disabled || busy}
        onclick={() => choose(option.name)}
      >
        <span class="mark" class:on class:square={poll.multiple}>
          {#if on}<Icon name="check" size={14} />{/if}
        </span>
        <span class="name">{option.name}</span>
        <span class="count">{option.votes}</span>
        <span class="bar"><span style:width="{voteShare(option.votes, poll.options)}%"></span></span>
      </button>
    {/each}
  </div>
  {#if poll.voters > 0}
    <button class="view" aria-expanded={showVotes} onclick={() => (showVotes = !showVotes)}>
      {showVotes ? t("Hide votes") : t("View votes")}
    </button>
    {#if showVotes}
      <ul class="votes">
        {#each poll.options.filter((o) => o.votes > 0) as option (option.name)}
          <li>
            <span class="tally">
              <strong>{option.name}</strong>
              <span>{tn("{count} vote", "{count} votes", option.votes)}</span>
            </span>
            <span class="voters">{[...(option.mine ? [t("You")] : []), ...option.voters].join(", ")}</span>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</div>

<style>
  .poll {
    display: flex;
    flex-direction: column;
    width: 300px;
    max-width: 100%;
  }
  .question {
    font-size: 15px;
    font-weight: 500;
    overflow-wrap: anywhere;
  }
  .hint {
    margin: 2px 0 6px;
    color: var(--wa-secondary);
    font-size: 12.5px;
  }
  .options {
    display: grid;
    gap: 2px;
  }
  .option {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: 6px 10px;
    padding: 6px 2px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--wa-text);
    font: inherit;
    font-size: 14.2px;
    text-align: left;
    cursor: pointer;
  }
  .option:hover:not(:disabled) {
    background: var(--wa-quote-bg);
  }
  .option:disabled {
    cursor: default;
  }
  .mark {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    box-sizing: border-box;
    border: 2px solid var(--wa-secondary);
    border-radius: 50%;
    color: var(--wa-on-green);
  }
  .mark.square {
    border-radius: 4px;
  }
  .mark.on {
    border-color: var(--wa-green);
    background: var(--wa-green);
  }
  .name {
    overflow-wrap: anywhere;
  }
  .count {
    color: var(--wa-secondary);
    font-size: 13px;
  }
  .bar {
    grid-column: 2 / 4;
    height: 6px;
    overflow: hidden;
    border-radius: 3px;
    background: var(--wa-quote-bg);
  }
  .bar span {
    display: block;
    height: 100%;
    border-radius: 3px;
    background: var(--wa-green);
    transition: width 0.2s;
  }
  .view {
    margin-top: 8px;
    padding: 9px 8px 4px;
    border: 0;
    border-top: 1px solid var(--wa-border);
    background: none;
    color: var(--wa-tick-read);
    font: inherit;
    font-size: 14px;
    cursor: pointer;
  }
  .view:hover {
    text-decoration: underline;
  }
  .votes {
    display: grid;
    gap: 8px;
    margin: 8px 0 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
  }
  .votes li {
    display: grid;
    gap: 2px;
  }
  .tally {
    display: flex;
    justify-content: space-between;
    gap: 10px;
  }
  .tally span,
  .voters {
    color: var(--wa-secondary);
  }
  .voters {
    overflow-wrap: anywhere;
  }
</style>
