<script lang="ts">
  import { onMount } from "svelte";

  import Row from "$lib/components/settings/Row.svelte";
  import Section from "$lib/components/settings/Section.svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { app, type AppInfo, type UpdateInfo } from "$lib/ipc";
  import { openReport } from "$lib/reporting/request.svelte";

  import Page from "../Page.svelte";

  const REPOSITORY = "https://github.com/quantforge-br/fastzap";
  let info = $state<AppInfo | null>(null);
  let update = $state<UpdateInfo | null>(null);
  let showDetails = $state(false);
  let copied = $state(false);
  let notice = $state("");

  onMount(() => {
    app.info().then((i) => (info = i));
    app.updateInfo().then((u) => (update = u));
  });

  function details(i: AppInfo): [string, string][] {
    return [
      [t("Version"), i.version],
      [t("Web view"), i.webview_version],
      [t("System"), `${i.os} ${i.arch}`],
      [t("Session"), [i.desktop, i.session_type].filter(Boolean).join(" / ")],
      [t("Packaging"), i.packaging],
      [t("Channel"), i.channel],
      [t("Provider"), i.provider],
      [t("Repository"), i.repository],
    ].filter(([, v]) => v) as [string, string][];
  }

  const PLATFORMS: Record<string, string> = { windows: "Windows", macos: "macOS" };

  function subtitle(os: string): string {
    const platform = PLATFORMS[os];
    return platform ? t("WhatsApp Web for {platform}", { platform }) : t("WhatsApp Web for Linux");
  }

  async function copyInfo() {
    if (!info) return;
    const text = [`FastZap ${info.version}`, ...details(info).slice(1).map(([k, v]) => `${k}: ${v}`)].join("\n");
    try {
      await navigator.clipboard.writeText(text);
    } catch (e) {
      console.warn("could not copy the system information", e);
      return;
    }
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }
</script>

<Page title={t("About")} description={t("Information about FastZap, the project, and support.")}>
  <div class="identity">
    <img src="/favicon.png" alt="" />
    <div>
      <h2>FastZap</h2>
      {#if info}
        <p class="muted">{subtitle(info.os)}</p>
        <p class="muted">{t("Version {version}", { version: info.version })}</p>
      {/if}
    </div>
  </div>

  <Section title={t("Project and support")}>
    {#if update}
      <Row
        title={t("FastZap {version} is available").replace("{version}", update.latest)}
        description={t("Visit the official website")}
      >
        {#snippet control()}
          <a
            class="btn primary"
            href={update?.download_url}
            target="_blank"
            rel="noreferrer"
            aria-label={t("Visit the official website")}>↗</a
          >
        {/snippet}
      </Row>
    {/if}
    <Row title={t("Project page")} description={t("Official website, downloads, and documentation.")}>
      {#snippet control()}
        <a class="btn" href={REPOSITORY} target="_blank" rel="noreferrer" aria-label={t("Project page")}>↗</a>
      {/snippet}
    </Row>
    <Row title={t("Report a problem")} description={t("Report bugs or suggest improvements on GitHub.")}>
      {#snippet control()}
        <button class="btn" aria-label={t("Report a problem")} onclick={() => openReport()}>↗</button>
      {/snippet}
    </Row>
  </Section>

  <Section title={t("Information")}>
    <Row title={t("Technical details")}>
      {#if showDetails && info}
        <dl>
          {#each details(info) as [key, value] (key)}
            <dt>{key}</dt>
            <dd>{value}</dd>
          {/each}
        </dl>
      {/if}
      {#snippet control()}
        <button
          class="btn"
          aria-label={t("Technical details")}
          aria-expanded={showDetails}
          onclick={() => (showDetails = !showDetails)}
        >
          {showDetails ? "▴" : "▾"}
        </button>
      {/snippet}
    </Row>
    <Row title={t("License")} description="GPL-3.0-or-later">
      {#snippet control()}
        <button
          class="btn"
          aria-label={t("License")}
          onclick={() =>
            (notice = t(
              "FastZap is free software licensed under GNU General Public License v3.0 (GPL-3.0-or-later).",
            ))}>ⓘ</button
        >
      {/snippet}
    </Row>
    <Row title={t("Credits and contributors")}>
      {#snippet control()}
        <button
          class="btn"
          aria-label={t("Credits and contributors")}
          onclick={() =>
            (notice = t("Thanks to everyone who contributes translations, code, testing, and feedback."))}>ⓘ</button
        >
      {/snippet}
    </Row>
  </Section>
  {#if notice}<p class="info-box">{notice}</p>{/if}

  <div class="footer">
    <button class="btn" onclick={copyInfo}>{copied ? t("Information copied") : t("Copy system information")}</button>
    <p class="muted">{t("FastZap is an independent project and is not affiliated with WhatsApp or Meta.")}</p>
  </div>
</Page>

<style>
  .identity {
    display: flex;
    gap: 16px;
    align-items: center;
    margin-bottom: 24px;
  }
  .identity img {
    width: 64px;
    height: 64px;
  }
  .identity h2 {
    margin: 0;
  }
  .identity p {
    margin: 2px 0 0;
  }
  a.btn {
    text-decoration: none;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 4px 12px;
    margin: 8px 0 0;
    font-size: 12px;
  }
  dt {
    opacity: 0.7;
  }
  dd {
    margin: 0;
    word-break: break-all;
  }
  .footer {
    display: flex;
    flex-direction: column;
    gap: 8px;
    align-items: flex-start;
  }
</style>
