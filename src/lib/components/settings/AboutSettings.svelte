<script lang="ts">
  import { onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { check } from "@tauri-apps/plugin-updater";
  import { relaunch } from "@tauri-apps/plugin-process";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { RefreshCw, Download, ExternalLink } from "lucide-svelte";
  import logoSvg from "$lib/assets/logo.svg";
  import SettingsCard from "./SettingsCard.svelte";
  import { primaryButton, secondaryButton } from "./styles";

  let version = $state("…");
  let checking = $state(false);
  let updating = $state(false);
  let update = $state<{ version: string; body: string } | null>(null);

  onMount(() => {
    getVersion().then((v) => (version = v)).catch(() => {});
  });

  async function checkForUpdates() {
    checking = true;
    update = null;
    try {
      const u = await check();
      if (u) update = { version: u.version, body: u.body ?? "" };
      else toastStore.success(i18n.t.upToDate);
    } catch {
      toastStore.error(i18n.t.updateFailed);
    } finally {
      checking = false;
    }
  }

  async function install() {
    updating = true;
    try {
      const u = await check();
      if (u) {
        await u.downloadAndInstall();
        toastStore.success(i18n.t.updateRestart);
        setTimeout(() => relaunch(), 1500);
      }
    } catch (e) {
      toastStore.error(`${i18n.t.updateFailed}: ${e}`);
    } finally {
      updating = false;
    }
  }
</script>

<div class="space-y-4">
  <SettingsCard>
    <div class="flex items-center gap-4 px-4 py-4">
      <img src={logoSvg} alt="GitFerrum" class="h-12 w-12" />
      <div class="min-w-0 flex-1">
        <h3 class="text-sm font-semibold text-text-primary">{i18n.t.appName}</h3>
        <p class="text-xs text-text-secondary">{i18n.t.appSubtitle}</p>
        <p class="mt-1 text-[11px] text-text-muted">{i18n.t.version} <span class="font-mono text-text-primary">{version}</span></p>
      </div>
      <a href="https://gitferrum.com" target="_blank" rel="noopener noreferrer" class={secondaryButton}>
        <ExternalLink size={12} />
        {i18n.t.website}
      </a>
    </div>
  </SettingsCard>

  <SettingsCard title={i18n.t.updates}>
    <div class="px-4 py-3">
      {#if update}
        <p class="mb-2 text-xs text-text-primary">{i18n.t.updateMessage(update.version)}</p>
        {#if update.body}
          <div class="mb-3 max-h-[140px] overflow-y-auto whitespace-pre-wrap rounded-md border border-border bg-bg-primary p-2 text-[11px] text-text-secondary">{update.body}</div>
        {/if}
        <button onclick={install} disabled={updating} class={primaryButton}>
          {#if updating}<RefreshCw size={12} class="animate-spin" /> {i18n.t.updating}{:else}<Download size={12} /> {i18n.t.updateNow}{/if}
        </button>
      {:else}
        <button onclick={checkForUpdates} disabled={checking} class={secondaryButton}>
          <RefreshCw size={12} class={checking ? "animate-spin" : ""} />
          {checking ? i18n.t.checkingUpdates : i18n.t.checkForUpdates}
        </button>
      {/if}
    </div>
  </SettingsCard>
</div>
