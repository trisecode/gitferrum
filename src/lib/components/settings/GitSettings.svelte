<script lang="ts">
  import { onMount } from "svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { uiStore, AUTO_FETCH_OPTIONS } from "$lib/stores/ui.svelte";
  import { identityStore } from "$lib/stores/identity.svelte";
  import { getGitConfig, setGitConfig } from "$lib/services/git";
  import type { PullMode } from "$lib/types";
  import { RefreshCw } from "lucide-svelte";
  import SettingsCard from "./SettingsCard.svelte";
  import SettingRow from "./SettingRow.svelte";
  import { input, primaryButton, segment } from "./styles";

  let name = $state("");
  let email = $state("");
  let saved = $state({ name: "", email: "" });
  let loading = $state(true);
  let saving = $state(false);
  let dirty = $derived(name !== saved.name || email !== saved.email);

  const pullModes: { value: PullMode; label: () => string }[] = [
    { value: "merge", label: () => i18n.t.pullModeMerge },
    { value: "rebase", label: () => i18n.t.pullModeRebase },
    { value: "ff-only", label: () => i18n.t.pullModeFfOnly },
  ];

  onMount(async () => {
    try {
      const c = await getGitConfig();
      name = c.name;
      email = c.email;
      saved = { name: c.name, email: c.email };
    } catch {
      toastStore.error("Failed to load git config");
    } finally {
      loading = false;
    }
  });

  async function save() {
    saving = true;
    try {
      await setGitConfig(name, email);
      saved = { name, email };
      toastStore.success(i18n.t.gitConfigSaved);
      await identityStore.reload();
    } catch (e) {
      toastStore.error(String(e));
    } finally {
      saving = false;
    }
  }
</script>

<div class="space-y-4">
  <SettingsCard title={i18n.t.gitConfiguration} description={i18n.t.gitConfigDescription}>
    {#snippet actions()}
      <button onclick={save} disabled={!dirty || saving || loading} class={primaryButton}>
        {#if saving}<RefreshCw size={12} class="animate-spin" />{/if}
        {i18n.t.save}
      </button>
    {/snippet}
    <SettingRow label={i18n.t.gitUserName} for="git-name">
      <input id="git-name" type="text" bind:value={name} disabled={loading} placeholder={i18n.t.gitUserNamePlaceholder} class={input} />
    </SettingRow>
    <SettingRow label={i18n.t.gitUserEmail} for="git-email">
      <input id="git-email" type="email" bind:value={email} disabled={loading} placeholder={i18n.t.gitUserEmailPlaceholder} class={input} />
    </SettingRow>
  </SettingsCard>

  <SettingsCard title={i18n.t.network}>
    <SettingRow label={i18n.t.pullMode} hint={i18n.t.pullModeHint}>
      <div class="grid grid-cols-3 gap-1.5">
        {#each pullModes as mode}
          <button onclick={() => uiStore.setPullMode(mode.value)} class={segment(uiStore.pullMode === mode.value)}>{mode.label()}</button>
        {/each}
      </div>
    </SettingRow>
    <SettingRow label={i18n.t.autoFetch} hint={i18n.t.autoFetchHint}>
      <div class="grid grid-cols-4 gap-1.5">
        {#each AUTO_FETCH_OPTIONS as minutes}
          <button onclick={() => uiStore.setAutoFetch(minutes)} class={segment(uiStore.autoFetchMinutes === minutes)}>
            {minutes === 0 ? i18n.t.autoFetchOff : i18n.t.autoFetchEvery(minutes)}
          </button>
        {/each}
      </div>
    </SettingRow>
  </SettingsCard>
</div>
