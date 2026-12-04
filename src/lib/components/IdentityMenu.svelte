<script lang="ts">
  import { identityStore } from "$lib/stores/identity.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { untrack } from "svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { profileProblem } from "$lib/utils/profiles";
  import type { SavedProfile } from "$lib/types";
  import { UserRound, Lock, Check, Globe, Settings2, Sparkles, X } from "lucide-svelte";

  let open = $state(false);

  // Follow the active repository.
  $effect(() => {
    const path = repoStore.activeRepo?.repoPath ?? null;
    untrack(() => identityStore.load(path));
  });

  async function use(profile: SavedProfile) {
    open = false;
    const problem = profileProblem(profile);
    if (problem) {
      toastStore.error(
        problem === "name" ? i18n.t.profileNeedsName : problem === "email" ? i18n.t.profileNeedsEmail : i18n.t.profileNeedsKey,
      );
      return;
    }
    try {
      await identityStore.apply(profile, "repo");
      toastStore.success(i18n.t.profileApplied(profile.label || profile.name));
    } catch (e) {
      toastStore.error(String(e));
    }
  }

  async function useGlobal() {
    open = false;
    try {
      await identityStore.clearLocal();
    } catch (e) {
      toastStore.error(String(e));
    }
  }

  function manage() {
    open = false;
    uiStore.settingsTab = "profiles";
    uiStore.settingsOpen = true;
  }

  let id = $derived(identityStore.identity);
  let label = $derived(identityStore.current?.label || id?.name || i18n.t.noIdentity);
</script>

<div class="relative flex items-center gap-2">
  {#if identityStore.suggestion}
    {@const s = identityStore.suggestion}
    <span data-profile-suggestion class="flex items-center gap-1.5 rounded bg-accent/15 px-2 py-0.5 text-accent">
      <Sparkles size={11} />
      <span class="hidden @[48rem]:inline">{i18n.t.profileSuggestion(s.label || s.name)}</span>
      <button onclick={() => use(s)} class="font-semibold hover:underline">{i18n.t.useProfile}</button>
      <button onclick={() => identityStore.dismissSuggestion()} aria-label={i18n.t.dismiss} class="opacity-70 hover:opacity-100">
        <X size={11} />
      </button>
    </span>
  {/if}

  <button
    data-identity
    onclick={() => (open = !open)}
    title={id ? `${id.name} <${id.email}> — ${identityStore.isLocal ? i18n.t.identityLocal : i18n.t.identityGlobal}` : i18n.t.noIdentity}
    class="flex items-center gap-1 rounded px-2 py-0.5 transition-colors hover:bg-bg-hover"
    class:text-accent={identityStore.isLocal}
  >
    <UserRound size={12} />
    <span class="max-w-[160px] truncate">{label}</span>
    {#if identityStore.signCommits}
      <Lock size={10} />
    {/if}
  </button>

  {#if open}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="fixed inset-0 z-40" onclick={() => (open = false)}></div>
    <div
      role="menu"
      class="absolute bottom-7 right-0 z-50 w-72 rounded-md border border-border bg-bg-secondary py-1 text-xs shadow-xl"
    >
      {#if id}
        <div class="border-b border-border px-3 py-2">
          <div class="font-medium text-text-primary">{id.name || "—"}</div>
          <div class="text-text-muted">{id.email || "—"}</div>
          <div class="mt-1 text-[10px] uppercase tracking-wide text-text-muted">
            {identityStore.isLocal ? i18n.t.identityLocal : i18n.t.identityGlobal}
            {#if identityStore.signCommits} · {i18n.t.signed}{/if}
          </div>
        </div>
      {/if}

      {#each identityStore.profiles as profile (profile.id)}
        <button
          role="menuitem"
          onclick={() => use(profile)}
          disabled={!repoStore.activeRepo}
          class="flex w-full items-center gap-2 px-3 py-1.5 text-left text-text-primary hover:bg-bg-hover disabled:opacity-50"
        >
          <span class="w-3">
            {#if identityStore.current?.id === profile.id}<Check size={12} class="text-accent" />{/if}
          </span>
          <span class="min-w-0 flex-1 truncate">
            {profile.label || profile.name}
            <span class="text-text-muted">&lt;{profile.email}&gt;</span>
          </span>
          {#if profile.sign}<Lock size={10} class="text-text-muted" />{/if}
        </button>
      {/each}

      {#if identityStore.isLocal}
        <button
          role="menuitem"
          onclick={useGlobal}
          class="flex w-full items-center gap-2 px-3 py-1.5 text-left text-text-primary hover:bg-bg-hover"
        >
          <Globe size={12} />
          {i18n.t.useGlobalIdentity}
        </button>
      {/if}

      <div class="my-1 border-t border-border"></div>
      <button
        role="menuitem"
        onclick={manage}
        class="flex w-full items-center gap-2 px-3 py-1.5 text-left text-text-primary hover:bg-bg-hover"
      >
        <Settings2 size={12} />
        {i18n.t.manageProfiles}
      </button>
    </div>
  {/if}
</div>
