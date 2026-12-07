<script lang="ts">
  import { open as openUrl } from "@tauri-apps/plugin-shell";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { trackerStore } from "$lib/stores/trackers.svelte";
  import { trackerConnect, trackerDisconnect } from "$lib/services/git";
  import { errorMessage } from "$lib/services/network";
  import { accountLabel, trackerErrorCode, trackerName } from "$lib/utils/trackers";
  import type { TrackerAccount, TrackerKind } from "$lib/types";
  import { RefreshCw, ExternalLink, Unplug, Check } from "lucide-svelte";
  import SettingsCard from "./SettingsCard.svelte";
  import SettingRow from "./SettingRow.svelte";
  import { input, primaryButton, secondaryButton, segment } from "./styles";

  let kind = $state<TrackerKind>("jira");
  let site = $state("");
  let username = $state("");
  let token = $state("");
  let busy = $state(false);
  let error = $state("");

  const kinds: TrackerKind[] = ["jira", "linear", "azure"];

  let tokenUrl = $derived(
    kind === "jira"
      ? "https://id.atlassian.com/manage-profile/security/api-tokens"
      : kind === "linear"
        ? "https://linear.app/settings/account/security"
        : `https://dev.azure.com/${encodeURIComponent(site.trim() || "_")}/_usersSettings/tokens`,
  );
  let ready = $derived(!!token.trim() && (kind === "linear" || !!site.trim()) && (kind !== "jira" || !!username.trim()));

  function pick(k: TrackerKind) {
    kind = k;
    site = "";
    username = "";
    token = "";
    error = "";
  }

  async function connect(e: SubmitEvent) {
    e.preventDefault();
    if (!ready || busy) return;
    busy = true;
    error = "";
    try {
      const wanted: TrackerAccount = { kind, site: kind === "linear" ? "" : site, username: kind === "jira" ? username : "" };
      const { account, name } = await trackerConnect(wanted, token);
      trackerStore.add({ ...account, name });
      toastStore.success(i18n.t.trkConnectedAs(accountLabel(account), name));
      site = "";
      username = "";
      token = "";
    } catch (err) {
      const code = trackerErrorCode(err);
      error =
        code === "auth" ? i18n.t.trkAuth : code === "bad-site" ? i18n.t.trkBadSite : code === "bad-email" ? i18n.t.trkBadEmail : errorMessage(err);
    } finally {
      busy = false;
    }
  }

  async function disconnect(account: TrackerAccount) {
    try {
      await trackerDisconnect(account);
    } catch (e) {
      toastStore.error(errorMessage(e));
      return;
    }
    trackerStore.remove(account);
    toastStore.success(i18n.t.trkDisconnected(accountLabel(account)));
  }
</script>

<div class="space-y-4">
  <SettingsCard title={i18n.t.integrations}>
    {#each trackerStore.accounts as a (a.kind + a.site + a.username)}
      <div data-trk-account={accountLabel(a)} class="flex items-center gap-3 px-4 py-2.5">
        <Check size={14} class="shrink-0 text-diff-add" />
        <div class="min-w-0 flex-1">
          <div class="text-xs font-medium text-text-primary">{accountLabel(a)}</div>
          <div class="truncate text-[11px] text-text-muted">{a.name}{a.username ? ` · ${a.username}` : ""}</div>
        </div>
        <button onclick={() => disconnect(a)} data-trk-disconnect class={secondaryButton}><Unplug size={12} />{i18n.t.trkDisconnect}</button>
      </div>
    {:else}
      <p data-trk-none class="px-4 py-5 text-center text-xs text-text-muted">{i18n.t.trkNone}</p>
    {/each}
  </SettingsCard>

  <SettingsCard title={i18n.t.trkConnectTo}>
    <form onsubmit={connect} data-trk-form>
      <div class="grid grid-cols-3 gap-1.5 px-4 py-3">
        {#each kinds as k}
          <button type="button" onclick={() => pick(k)} data-trk-kind={k} class={segment(kind === k)}>{trackerName(k)}</button>
        {/each}
      </div>
      {#if kind === "jira"}
        <SettingRow label={i18n.t.trkJiraSite} for="trk-site">
          <input id="trk-site" bind:value={site} data-trk-site placeholder="acme.atlassian.net" spellcheck="false" class={input} />
        </SettingRow>
        <SettingRow label={i18n.t.trkEmail} for="trk-user">
          <input id="trk-user" type="email" bind:value={username} data-trk-username autocomplete="username" class={input} />
        </SettingRow>
      {:else if kind === "azure"}
        <SettingRow label={i18n.t.trkAzureOrg} for="trk-site">
          <input id="trk-site" bind:value={site} data-trk-site placeholder="dev.azure.com/acme" spellcheck="false" class={input} />
        </SettingRow>
      {/if}
      <SettingRow
        label={kind === "jira" ? i18n.t.trkApiToken : kind === "linear" ? i18n.t.trkApiKey : i18n.t.trkPat}
        hint={kind === "jira" ? i18n.t.trkJiraHint : kind === "linear" ? i18n.t.trkLinearHint : i18n.t.trkAzureHint}
        for="trk-token"
      >
        <input id="trk-token" type="password" bind:value={token} data-trk-token autocomplete="off" class={input} />
      </SettingRow>
      <div class="flex items-center gap-2 px-4 py-2.5">
        <button type="button" onclick={() => openUrl(tokenUrl)} class="flex items-center gap-1 text-[11px] text-accent hover:underline">
          <ExternalLink size={11} />{i18n.t.trkGetToken}
        </button>
        {#if error}
          <p data-trk-error class="min-w-0 flex-1 text-right text-[11px] text-diff-remove">{error}</p>
        {:else}
          <div class="flex-1"></div>
        {/if}
        <button type="submit" disabled={!ready || busy} data-trk-connect class={primaryButton}>
          {#if busy}<RefreshCw size={12} class="animate-spin" />{/if}
          {i18n.t.trkConnect}
        </button>
      </div>
    </form>
  </SettingsCard>
</div>
