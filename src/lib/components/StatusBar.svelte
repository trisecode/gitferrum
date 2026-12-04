<script lang="ts">
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { GitBranch, PanelRight, SquareTerminal } from "lucide-svelte";
  import { shortcutsStore } from "$lib/stores/shortcuts.svelte";
  import IdentityMenu from "./IdentityMenu.svelte";

  let repoState = $derived(repoStore.activeRepo?.operation ?? "normal");
  let changeCount = $derived(
    (repoStore.status?.staged.length ?? 0) +
      (repoStore.status?.unstaged.length ?? 0) +
      (repoStore.status?.untracked.length ?? 0) +
      (repoStore.status?.conflicted.length ?? 0),
  );

  const stateLabels: Record<string, string> = {
    merge: "repoStateMerging",
    rebase: "repoStateRebasing",
    "cherry-pick": "repoStateCherryPick",
    revert: "repoStateReverting",
  };
</script>

<footer class="@container col-span-full flex items-center justify-between border-t border-border bg-bg-secondary px-3 py-1 text-xs text-text-secondary">
  <div class="flex items-center gap-3">
    {#if repoStore.currentBranch}
      <span class="flex items-center gap-1">
        <GitBranch size={12} />
        <span class="font-medium text-text-primary">{repoStore.currentBranch}</span>
      </span>
    {/if}

    {#if repoState !== "normal"}
      <span class="flex items-center gap-1 rounded bg-yellow-400/20 px-2 py-0.5 text-[10px] font-bold text-yellow-400">
        {i18n.t[stateLabels[repoState] as keyof typeof i18n.t] ?? repoState.toUpperCase()}
      </span>
    {/if}

    {#if repoStore.status}
      {#if repoStore.status.ahead > 0}
        <span>↑{repoStore.status.ahead}</span>
      {/if}
      {#if repoStore.status.behind > 0}
        <span>↓{repoStore.status.behind}</span>
      {/if}
    {/if}
  </div>

  <div class="flex items-center gap-3">
    <IdentityMenu />
    <button
      data-terminal-toggle
      onclick={() => (uiStore.terminalOpen = !uiStore.terminalOpen)}
      title={`${i18n.t.terminal}${shortcutsStore.label("toggleTerminal") ? ` (${shortcutsStore.label("toggleTerminal")})` : ""}`}
      aria-label={i18n.t.terminal}
      class="flex items-center gap-1 rounded px-2 py-0.5 transition-colors hover:bg-bg-hover"
      class:text-accent={uiStore.terminalOpen}
    >
      <SquareTerminal size={12} />
      <span>{i18n.t.terminal}</span>
    </button>
    {#if repoStore.status}
      <button
        onclick={() => { uiStore.detailPaneOpen = false; uiStore.changesPanelOpen = !uiStore.changesPanelOpen; }}
        class="relative flex items-center gap-1 rounded px-2 py-0.5 transition-colors hover:bg-bg-hover"
        class:text-accent={uiStore.changesPanelOpen}
      >
        <PanelRight size={12} />
        <span>{i18n.t.nChanges(changeCount)}</span>
        {#if changeCount > 0}
          <span class="h-1.5 w-1.5 rounded-full bg-accent"></span>
        {/if}
      </button>
    {/if}
  </div>
</footer>
