<script lang="ts">
  import type { DiffResult, FileCommit } from "$lib/types";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { getFileHistory, getCommitFileDiff } from "$lib/services/git";
  import { openFileView } from "$lib/services/repo-actions";
  import { errorMessage } from "$lib/services/network";
  import { relativeTime } from "$lib/utils/time";
  import DiffView from "../detail/DiffView.svelte";
  import { History, ScanEye, GitCommitVertical } from "lucide-svelte";

  let { path }: { path: string } = $props();

  let commits = $state<FileCommit[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let selected = $state<FileCommit | null>(null);
  let diff = $state<DiffResult | null>(null);

  $effect(() => {
    const repo = repoStore.activeRepo;
    const p = path;
    if (!repo) return;
    loading = true;
    error = null;
    selected = null;
    diff = null;
    getFileHistory(repo.repoPath, p)
      .then((list) => {
        if (path !== p) return;
        commits = list;
        if (list.length) select(list[0]);
      })
      .catch((e) => (error = errorMessage(e)))
      .finally(() => (loading = false));
  });

  async function select(c: FileCommit) {
    const repo = repoStore.activeRepo;
    if (!repo) return;
    selected = c;
    try {
      const d = await getCommitFileDiff(repo.repoPath, c.oid, c.path, c.old_path, uiStore.ignoreWhitespace);
      if (selected === c) diff = d;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  const statusColor: Record<string, string> = {
    A: "text-diff-add",
    D: "text-diff-remove",
    R: "text-blue-400",
    C: "text-blue-400",
  };
</script>

<div class="flex h-full flex-col">
  <div class="flex items-center gap-2 border-b border-border px-3 py-1.5 text-xs">
    <History size={13} class="shrink-0 text-accent" />
    <span class="truncate font-mono text-text-primary" title={path}>{path}</span>
    <div class="flex-1"></div>
    <button
      onclick={() => openFileView({ mode: "blame", path, rev: null })}
      class="flex shrink-0 items-center gap-1 rounded px-1.5 py-0.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary"
    >
      <ScanEye size={12} /> {i18n.t.blame}
    </button>
  </div>

  {#if loading}
    <div class="p-4 text-center text-xs text-text-muted">{i18n.t.loading}</div>
  {:else if error}
    <div class="m-3 rounded border border-diff-remove/40 bg-diff-remove-bg px-3 py-2 text-xs text-diff-remove">{error}</div>
  {:else if commits.length === 0}
    <div class="p-4 text-center text-xs text-text-muted">{i18n.t.noFileHistory}</div>
  {:else}
    <div class="max-h-[40%] shrink-0 overflow-y-auto border-b border-border">
      {#each commits as c (c.oid)}
        <button
          onclick={() => select(c)}
          class="flex w-full items-center gap-2 px-3 py-1 text-left text-xs hover:bg-bg-hover"
          class:bg-bg-hover={selected?.oid === c.oid}
        >
          <span class="w-3 shrink-0 font-mono font-bold {statusColor[c.status] ?? 'text-yellow-400'}">{c.status || "·"}</span>
          <span class="shrink-0 font-mono text-accent">{c.short_oid}</span>
          <span class="min-w-0 flex-1 truncate text-text-primary" title={c.subject}>{c.subject}</span>
          <span class="hidden shrink-0 truncate text-text-muted md:inline md:max-w-[110px]">{c.author_name}</span>
          <span class="shrink-0 text-text-muted">{relativeTime(c.timestamp, i18n.t)}</span>
        </button>
      {/each}
    </div>

    {#if selected}
      <div class="flex items-center gap-1 border-b border-border px-3 py-1 text-xs">
        {#if selected.old_path}
          <span class="truncate font-mono text-text-muted">{selected.old_path} → {selected.path}</span>
        {/if}
        <div class="flex-1"></div>
        <button
          onclick={() => selected && uiStore.revealCommit(selected.oid)}
          class="flex items-center gap-1 rounded px-1.5 py-0.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary"
        >
          <GitCommitVertical size={12} /> {i18n.t.showCommit}
        </button>
        {#if selected.status !== "D"}
          <button
            onclick={() => selected && openFileView({ mode: "blame", path: selected.path, rev: selected.oid })}
            class="flex items-center gap-1 rounded px-1.5 py-0.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary"
          >
            <ScanEye size={12} /> {i18n.t.blameAtCommit}
          </button>
        {/if}
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto">
        {#if diff}
          <DiffView files={diff.files} context={null} source={selected ? { kind: "commit", commit: selected.oid } : null} onoptions={() => selected && select(selected)} />
        {/if}
      </div>
    {/if}
  {/if}
</div>
