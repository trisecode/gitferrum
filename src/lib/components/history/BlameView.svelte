<script lang="ts">
  import type { BlameResult, FileDiff } from "$lib/types";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { blameFile } from "$lib/services/git";
  import { openFileView } from "$lib/services/repo-actions";
  import { errorMessage } from "$lib/services/network";
  import { relativeTime } from "$lib/utils/time";
  import { highlightFile, type Token } from "$lib/utils/highlight";
  import { themeStore } from "$lib/stores/theme.svelte";
  import { displayContent } from "$lib/utils/diff-view";
  import { ScanEye, History } from "lucide-svelte";

  let { path, rev }: { path: string; rev: string | null } = $props();

  let blame = $state.raw<BlameResult | null>(null);
  let tokens = $state.raw<Token[][] | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);

  $effect(() => {
    const repo = repoStore.activeRepo;
    const [p, r] = [path, rev];
    if (!repo) return;
    loading = true;
    error = null;
    tokens = null;
    blameFile(repo.repoPath, p, r)
      .then((b) => {
        if (path !== p || rev !== r) return;
        blame = b;
        // Highlight the whole file by presenting it as one context-only hunk.
        const file: FileDiff = {
          path: p,
          old_path: null,
          status: "modified",
          is_binary: false,
          hunks: [
            {
              header: "",
              lines: b.lines.map((l) => ({
                kind: "context",
                content: l.content,
                old_line_no: l.line_no,
                new_line_no: l.line_no,
                no_eol: false,
              })),
            },
          ],
        };
        highlightFile(file, themeStore.resolved).then((h) => {
          if (blame === b) tokens = h?.[0] ?? null;
        });
      })
      .catch((e) => (error = errorMessage(e)))
      .finally(() => (loading = false));
  });

  /** Older commits fade: 0 (newest in this file) to 1 (oldest). */
  let ageOf = $derived.by(() => {
    if (!blame) return (_: number) => 0;
    const times = blame.commits.filter((c) => !c.uncommitted).map((c) => c.timestamp);
    const min = Math.min(...times);
    const max = Math.max(...times);
    return (t: number) => (max === min ? 0 : (max - t) / (max - min));
  });
</script>

<div class="flex h-full flex-col">
  <div class="flex items-center gap-2 border-b border-border px-3 py-1.5 text-xs">
    <ScanEye size={13} class="shrink-0 text-accent" />
    <span class="truncate font-mono text-text-primary" title={path}>{path}</span>
    <span class="shrink-0 font-mono text-text-muted">@ {rev ? rev.slice(0, 7) : i18n.t.workingTree}</span>
    <div class="flex-1"></div>
    <button
      onclick={() => openFileView({ mode: "history", path, rev: null })}
      class="flex shrink-0 items-center gap-1 rounded px-1.5 py-0.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary"
    >
      <History size={12} /> {i18n.t.fileHistory}
    </button>
  </div>

  {#if loading}
    <div class="p-4 text-center text-xs text-text-muted">{i18n.t.loading}</div>
  {:else if error}
    <div class="m-3 rounded border border-diff-remove/40 bg-diff-remove-bg px-3 py-2 text-xs text-diff-remove">{error}</div>
  {:else if blame}
    <div class="min-h-0 flex-1 overflow-auto font-mono text-xs leading-5">
      {#each blame.lines as line, i}
        {@const c = blame.commits[line.commit]}
        {@const first = i === 0 || blame.lines[i - 1].commit !== line.commit}
        {@const lineTokens = tokens?.[i]}
        <div class="flex" class:border-t={first && i > 0} class:border-border={first && i > 0}>
          <div
            class="flex w-[220px] shrink-0 items-center gap-2 overflow-hidden border-r border-border px-2"
            style:background-color={c.uncommitted ? "transparent" : `rgb(var(--blame-age) / ${0.18 - ageOf(c.timestamp) * 0.15})`}
          >
            {#if first}
              {#if c.uncommitted}
                <span class="truncate italic text-text-muted">{i18n.t.notCommittedYet}</span>
              {:else}
                <button
                  onclick={() => uiStore.revealCommit(c.oid)}
                  class="shrink-0 text-accent hover:underline"
                  title={`${c.summary}\n${c.author_name}`}
                >{c.short_oid}</button>
                <span class="min-w-0 flex-1 truncate font-sans text-text-secondary" title={c.summary}>{c.author_name}</span>
                <span class="shrink-0 font-sans text-[10px] text-text-muted">{relativeTime(c.timestamp, i18n.t)}</span>
              {/if}
            {/if}
          </div>
          <span class="w-10 shrink-0 select-none pr-2 text-right text-text-muted">{line.line_no}</span>
          <span class="whitespace-pre pr-4 text-text-primary">{#if lineTokens}{#each lineTokens as t}<span style:color={t.color}>{t.content}</span>{/each}{:else}{displayContent(line.content)}{/if}</span>
        </div>
      {/each}
    </div>
  {/if}
</div>
