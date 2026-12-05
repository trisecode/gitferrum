<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { check } from "@tauri-apps/plugin-updater";
  import { relaunch } from "@tauri-apps/plugin-process";
  import { uiStore, AUTO_FETCH_OPTIONS } from "$lib/stores/ui.svelte";
  import type { PullMode } from "$lib/types";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { availableLocales, localeNames, type Locale } from "$lib/i18n";
  import { X, Globe, Info, RefreshCw, Download, GitBranch, User, ExternalLink, Wifi, UsersRound, Wrench, Keyboard, Palette, Sparkles } from "lucide-svelte";
  import ToolsSettings from "./settings/ToolsSettings.svelte";
  import AiSettings from "./settings/AiSettings.svelte";
  import ShortcutsEditor from "./settings/ShortcutsEditor.svelte";
  import { themeStore, type ThemePref } from "$lib/stores/theme.svelte";
  import logoSvg from "$lib/assets/logo.svg";
  import { getGitConfig, setGitConfig } from "$lib/services/git";
  import { identityStore } from "$lib/stores/identity.svelte";
  import ProfilesEditor from "./settings/ProfilesEditor.svelte";

  type Tab = "general" | "git" | "tools" | "ai" | "shortcuts" | "profiles" | "about";
  let activeTab = $state<Tab>(uiStore.settingsTab ?? "general");

  const themes: { value: ThemePref; label: () => string }[] = [
    { value: "dark", label: () => i18n.t.themeDark },
    { value: "light", label: () => i18n.t.themeLight },
    { value: "system", label: () => i18n.t.themeSystem },
  ];
  uiStore.settingsTab = null;

  const pullModes: { value: PullMode; label: () => string }[] = [
    { value: "merge", label: () => i18n.t.pullModeMerge },
    { value: "rebase", label: () => i18n.t.pullModeRebase },
    { value: "ff-only", label: () => i18n.t.pullModeFfOnly },
  ];

  const segment = (active: boolean) =>
    `rounded border px-2 py-1.5 text-xs transition-colors ${
      active ? "border-accent bg-accent text-white" : "border-border bg-bg-primary text-text-primary hover:bg-bg-hover"
    }`;
  let appVersion = $state("...");
  let checking = $state(false);
  let updateInfo = $state<{ version: string; body: string } | null>(null);
  let isUpdating = $state(false);

  // Git config state
  let gitName = $state("");
  let gitEmail = $state("");
  let gitConfigLoading = $state(false);
  let gitConfigSaving = $state(false);

  $effect(() => {
    getVersion().then((v) => (appVersion = v));
  });

  $effect(() => {
    if (activeTab === "git") {
      loadGitConfig();
    }
  });

  async function loadGitConfig() {
    gitConfigLoading = true;
    try {
      const config = await getGitConfig();
      gitName = config.name;
      gitEmail = config.email;
    } catch {
      toastStore.error("Failed to load git config");
    } finally {
      gitConfigLoading = false;
    }
  }

  async function saveGitConfig() {
    gitConfigSaving = true;
    try {
      await setGitConfig(gitName, gitEmail);
      toastStore.success(i18n.t.gitConfigSaved);
      await identityStore.reload();
    } catch (e) {
      toastStore.error(String(e));
    } finally {
      gitConfigSaving = false;
    }
  }

  async function checkForUpdates() {
    checking = true;
    updateInfo = null;
    try {
      const update = await check();
      if (update) {
        updateInfo = { version: update.version, body: update.body ?? "" };
      } else {
        toastStore.success(i18n.t.upToDate);
      }
    } catch {
      toastStore.error(i18n.t.updateFailed);
    } finally {
      checking = false;
    }
  }

  async function handleUpdate() {
    isUpdating = true;
    try {
      const update = await check();
      if (update) {
        await update.downloadAndInstall();
        toastStore.success(i18n.t.updateRestart);
        setTimeout(() => relaunch(), 1500);
      }
    } catch (e) {
      toastStore.error(`${i18n.t.updateFailed}: ${e}`);
    } finally {
      isUpdating = false;
    }
  }

  const tabs = [
    { id: "general" as const, label: () => i18n.t.general, icon: Globe },
    { id: "git" as const, label: () => "Git", icon: GitBranch },
    { id: "tools" as const, label: () => i18n.t.tools, icon: Wrench },
    { id: "ai" as const, label: () => i18n.t.aiTab, icon: Sparkles },
    { id: "shortcuts" as const, label: () => i18n.t.shortcuts, icon: Keyboard },
    { id: "profiles" as const, label: () => i18n.t.profiles, icon: UsersRound },
    { id: "about" as const, label: () => i18n.t.about, icon: Info },
  ];
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/50"
  onkeydown={(e) => e.key === "Escape" && (uiStore.settingsOpen = false)}
>
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    role="dialog"
    aria-label={i18n.t.settings}
    tabindex="-1"
    class="{activeTab === 'profiles' || activeTab === 'shortcuts' ? 'w-[600px]' : 'w-[520px]'} max-h-[90vh] overflow-y-auto rounded-lg border border-border bg-bg-secondary shadow-2xl flex flex-col"
    onclick={(e) => e.stopPropagation()}
  >
    <!-- Header -->
    <div class="flex items-center justify-between border-b border-border px-4 py-2">
      <span class="text-sm font-semibold text-text-primary">{i18n.t.settings}</span>
      <button
        onclick={() => (uiStore.settingsOpen = false)}
        aria-label={i18n.t.close}
        title={i18n.t.close}
        class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary"
      >
        <X size={14} />
      </button>
    </div>

    <!-- Tabs -->
    <div class="flex gap-0.5 overflow-x-auto border-b border-border px-2">
      {#each tabs as tab}
        {@const Icon = tab.icon}
        <button
          onclick={() => (activeTab = tab.id)}
          class="flex shrink-0 items-center gap-1.5 px-2.5 py-2 text-xs font-medium transition-colors border-b-2 -mb-px"
          class:border-accent={activeTab === tab.id}
          class:text-accent={activeTab === tab.id}
          class:border-transparent={activeTab !== tab.id}
          class:text-text-secondary={activeTab !== tab.id}
          class:hover:text-text-primary={activeTab !== tab.id}
        >
          <Icon size={13} />
          {tab.label()}
        </button>
      {/each}
    </div>

    <!-- Content -->
    <div class="p-4 space-y-4 min-h-[180px]">
      {#if activeTab === "general"}
        <!-- Language -->
        <div>
          <label class="flex items-center gap-2 text-xs font-medium text-text-secondary mb-2">
            <Globe size={14} />
            {i18n.t.language}
          </label>
          <div class="grid grid-cols-3 gap-2">
            {#each availableLocales as locale}
              <button
                onclick={() => i18n.setLocale(locale)}
                class="rounded border px-3 py-2 text-sm transition-colors"
                class:border-accent={i18n.locale === locale}
                class:bg-accent={i18n.locale === locale}
                class:text-white={i18n.locale === locale}
                class:border-border={i18n.locale !== locale}
                class:bg-bg-primary={i18n.locale !== locale}
                class:text-text-primary={i18n.locale !== locale}
                class:hover:bg-bg-hover={i18n.locale !== locale}
              >
                {localeNames[locale]}
              </button>
            {/each}
          </div>
        </div>
        <!-- Theme -->
        <div>
          <span class="flex items-center gap-2 text-xs font-medium text-text-secondary mb-2">
            <Palette size={14} />
            {i18n.t.theme}
          </span>
          <div class="grid grid-cols-3 gap-2">
            {#each themes as th}
              <button data-theme-option={th.value} onclick={() => themeStore.set(th.value)} class={segment(themeStore.pref === th.value)}>
                {th.label()}
              </button>
            {/each}
          </div>
        </div>
      {:else if activeTab === "tools"}
        <ToolsSettings />
      {:else if activeTab === "ai"}
        <AiSettings />
      {:else if activeTab === "shortcuts"}
        <ShortcutsEditor />
      {:else if activeTab === "git"}
        <div class="space-y-4">
          <div>
            <label class="flex items-center gap-2 text-xs font-medium text-text-secondary mb-2">
              <User size={14} />
              {i18n.t.gitConfiguration}
            </label>
            <p class="text-xs text-text-secondary mb-3">{i18n.t.gitConfigDescription}</p>
          </div>

          {#if gitConfigLoading}
            <div class="flex items-center gap-2 text-sm text-text-secondary">
              <RefreshCw size={14} class="animate-spin" />
              {i18n.t.loading}
            </div>
          {:else}
            <div class="space-y-3">
              <div>
                <label for="git-name" class="block text-xs font-medium text-text-secondary mb-1">
                  {i18n.t.gitUserName}
                </label>
                <input
                  id="git-name"
                  type="text"
                  bind:value={gitName}
                  placeholder={i18n.t.gitUserNamePlaceholder}
                  class="w-full rounded border border-border bg-bg-primary px-3 py-1.5 text-sm text-text-primary placeholder:text-text-secondary/50 focus:border-accent focus:outline-none"
                />
              </div>
              <div>
                <label for="git-email" class="block text-xs font-medium text-text-secondary mb-1">
                  {i18n.t.gitUserEmail}
                </label>
                <input
                  id="git-email"
                  type="email"
                  bind:value={gitEmail}
                  placeholder={i18n.t.gitUserEmailPlaceholder}
                  class="w-full rounded border border-border bg-bg-primary px-3 py-1.5 text-sm text-text-primary placeholder:text-text-secondary/50 focus:border-accent focus:outline-none"
                />
              </div>
              <div class="flex justify-end">
                <button
                  onclick={saveGitConfig}
                  disabled={gitConfigSaving}
                  class="inline-flex items-center gap-1.5 rounded bg-accent px-3 py-1.5 text-sm font-medium text-white hover:bg-accent-hover disabled:opacity-50"
                >
                  {#if gitConfigSaving}
                    <RefreshCw size={14} class="animate-spin" />
                  {/if}
                  {i18n.t.save}
                </button>
              </div>
            </div>
          {/if}

          <div class="space-y-3 border-t border-border pt-4">
            <span class="flex items-center gap-2 text-xs font-medium text-text-secondary">
              <Wifi size={14} />
              {i18n.t.network}
            </span>
            <div>
              <div class="mb-1 text-xs text-text-primary">{i18n.t.pullMode}</div>
              <div class="grid grid-cols-3 gap-2">
                {#each pullModes as mode}
                  <button onclick={() => uiStore.setPullMode(mode.value)} class={segment(uiStore.pullMode === mode.value)}>
                    {mode.label()}
                  </button>
                {/each}
              </div>
              <p class="mt-1 text-[11px] text-text-muted">{i18n.t.pullModeHint}</p>
            </div>
            <div>
              <div class="mb-1 text-xs text-text-primary">{i18n.t.autoFetch}</div>
              <div class="grid grid-cols-4 gap-2">
                {#each AUTO_FETCH_OPTIONS as minutes}
                  <button onclick={() => uiStore.setAutoFetch(minutes)} class={segment(uiStore.autoFetchMinutes === minutes)}>
                    {minutes === 0 ? i18n.t.autoFetchOff : i18n.t.autoFetchEvery(minutes)}
                  </button>
                {/each}
              </div>
              <p class="mt-1 text-[11px] text-text-muted">{i18n.t.autoFetchHint}</p>
            </div>
          </div>
        </div>
      {:else if activeTab === "profiles"}
        <ProfilesEditor />
      {:else if activeTab === "about"}
        <!-- Version info -->
        <div class="flex flex-col items-center gap-4 py-2">
          <div class="flex items-center gap-3">
            <img src={logoSvg} alt="GitFerrum" class="h-12 w-12" />
            <div>
              <h3 class="text-sm font-semibold text-text-primary">{i18n.t.appName}</h3>
              <p class="text-xs text-text-secondary">{i18n.t.appSubtitle}</p>
            </div>
          </div>

          <div class="flex items-center gap-3">
            <div class="flex items-center gap-2 rounded-md border border-border bg-bg-primary px-4 py-2">
              <span class="text-xs text-text-secondary">{i18n.t.version}</span>
              <span class="text-sm font-mono font-semibold text-text-primary">{appVersion}</span>
            </div>
            <a
              href="https://gitferrum.com"
              target="_blank"
              rel="noopener noreferrer"
              class="inline-flex items-center gap-1.5 rounded-md border border-border bg-bg-primary px-4 py-2 text-sm text-accent hover:bg-bg-hover transition-colors"
            >
              <ExternalLink size={14} />
              {i18n.t.website}
            </a>
          </div>

          {#if updateInfo}
            <div class="w-full rounded-md border border-accent/30 bg-accent/5 p-3">
              <p class="text-sm text-text-primary mb-2">
                {i18n.t.updateMessage(updateInfo.version)}
              </p>
              {#if updateInfo.body}
                <div class="max-h-[100px] overflow-y-auto rounded border border-border bg-bg-primary p-2 text-xs text-text-secondary mb-3">
                  {updateInfo.body}
                </div>
              {/if}
              <button
                onclick={handleUpdate}
                disabled={isUpdating}
                class="inline-flex items-center gap-1.5 rounded bg-accent px-3 py-1.5 text-sm font-medium text-white hover:bg-accent-hover disabled:opacity-50"
              >
                {#if isUpdating}
                  <RefreshCw size={14} class="animate-spin" />
                  {i18n.t.updating}
                {:else}
                  <Download size={14} />
                  {i18n.t.updateNow}
                {/if}
              </button>
            </div>
          {:else}
            <button
              onclick={checkForUpdates}
              disabled={checking}
              class="inline-flex items-center gap-1.5 rounded border border-border bg-bg-primary px-3 py-1.5 text-sm text-text-primary hover:bg-bg-hover disabled:opacity-50"
            >
              {#if checking}
                <RefreshCw size={14} class="animate-spin" />
                {i18n.t.checkingUpdates}
              {:else}
                <RefreshCw size={14} />
                {i18n.t.checkForUpdates}
              {/if}
            </button>
          {/if}
        </div>
      {/if}
    </div>
  </div>
</div>
