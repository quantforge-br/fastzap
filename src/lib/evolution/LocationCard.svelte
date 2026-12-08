<script lang="ts">
  import { t } from "$lib/i18n/index.svelte";

  import Icon from "./Icon.svelte";
  import { coordinates, mapsUrl, type LocationDetails } from "./special";

  // A shared place: the sender's map picture, its name and address. Like in
  // WhatsApp Web, clicking it opens the place in the browser's map.
  let {
    place,
    onopen,
  }: {
    place: LocationDetails;
    onopen: (e: MouseEvent, url: string) => void;
  } = $props();

  const url = $derived(mapsUrl(place.latitude, place.longitude));
  const title = $derived(place.name || place.address || coordinates(place.latitude, place.longitude));
</script>

<a class="location" href={url} title={t("Open in maps")} onclick={(e) => onopen(e, url)}>
  <span class="map" class:blank={!place.thumbnail}>
    {#if place.thumbnail}
      <img src="data:image/jpeg;base64,{place.thumbnail}" alt="" />
    {:else}
      <span class="pin"><Icon name="location" size={40} /></span>
    {/if}
  </span>
  <span class="about">
    {#if place.live}<span class="live"><Icon name="location" size={16} />{t("Live location")}</span>{/if}
    <strong>{title}</strong>
    {#if place.name && place.address}<span class="address">{place.address}</span>{/if}
    {#if place.live}<span class="address">{t("Follow it on your phone.")}</span>{/if}
  </span>
</a>
{#if place.caption}<p class="caption">{place.caption}</p>{/if}

<style>
  .location {
    display: flex;
    flex-direction: column;
    width: 270px;
    max-width: 100%;
    overflow: hidden;
    border-radius: 6px;
    background: var(--wa-quote-bg);
    color: var(--wa-text);
    text-decoration: none;
  }
  .map {
    display: grid;
    place-items: center;
    height: 140px;
    overflow: hidden;
  }
  /* No picture of the place: a plain street grid under a pin. */
  .map.blank {
    background:
      linear-gradient(90deg, transparent 47%, var(--wa-border) 47% 53%, transparent 53%) 0 0 / 68px 100%,
      linear-gradient(0deg, transparent 46%, var(--wa-border) 46% 54%, transparent 54%) 0 0 / 100% 52px,
      var(--wa-active);
  }
  .map img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .pin {
    color: var(--wa-danger);
    filter: drop-shadow(0 2px 2px rgb(0 0 0 / 30%));
  }
  .about {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 10px;
    font-size: 14px;
  }
  .about strong {
    font-weight: 500;
    overflow-wrap: anywhere;
  }
  .address {
    color: var(--wa-secondary);
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  .live {
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--wa-green);
    font-size: 13px;
    font-weight: 600;
  }
  .caption {
    margin: 6px 0 0;
    font-size: 14.2px;
    line-height: 19px;
    white-space: pre-wrap;
  }
</style>
