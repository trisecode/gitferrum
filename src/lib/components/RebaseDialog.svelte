<script lang="ts">
  import type { RebaseAction, RebaseCommit, RebaseStep } from "$lib/types";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { getRebasePlan, interactiveRebase } from "$lib/services/git";
  import { handleOperationResult, refreshRepo } from "$lib/services/repo-actions";
  import { validateRebase, moveItem, squashGroups, reorderRisks } from "$lib/utils/conflict";
  import { generateSquashMessage, aiErrorMessage, isCancelled } from "$lib/services/ai";
  import { aiStore } from "$lib/stores/ai.svelte";
  import AiWorking from "./ai/AiWorking.svelte";
  import { X, GripVertical, ChevronUp, ChevronDown, GitCommitVertical, Sparkles, Combine, AlertTriangle } from "lucide-svelte";

  interface Row extends RebaseStep {
    commit: RebaseCommit;
    /** Position in the original history. */
    order: number;
  }

  let base = $derived(uiStore.rebaseDialog);
  let rows = $state<Row[]>([]);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let running = $state(false);
  let dragFrom = $state<number | null>(null);
  let dragOver = $state<number | null>(null);

  $effect(() => {
    const b = base;
    const repo = repoStore.activeRepo;
    if (!b || !repo) return;
    loading = true;
    loadError = null;
    getRebasePlan(repo.repoPath, b.base)
      .then((plan) => {
        const preset = b.preset ?? {};
        // A preset (squash from the graph) only works on the current branch.
        const missing = Object.keys(preset).some((oid) => !plan.some((c) => c.oid === oid));
        if (missing) {
          loadError = i18n.t.squashNotOnBranch;
          rows = [];
          return;
        }
        rows = plan.map((commit, order) => ({
          commit,
          order,
          oid: commit.oid,
          action: preset[commit.oid] ?? "pick",
          message: commit.subject,
        }));
      })
      .catch((e) => (loadError = String(e)))
      .finally(() => (loading = false));
  });

  const actions: { value: RebaseAction; label: () => string }[] = [
    { value: "pick", label: () => i18n.t.actionPick },
    { value: "reword", label: () => i18n.t.actionReword },
    { value: "edit", label: () => i18n.t.actionEdit },
    { value: "squash", label: () => i18n.t.actionSquash },
    { value: "fixup", label: () => i18n.t.actionFixup },
    { value: "drop", label: () => i18n.t.actionDrop },
  ];

  let problem = $derived(validateRebase(rows));

  /** Commits moved above one that changes the same files. */
  let risks = $derived(reorderRisks(rows.map((r) => ({ oid: r.oid, action: r.action, order: r.order, files: r.commit.files }))));
  const shortOf = (oid: string) => rows.find((r) => r.oid === oid)?.commit.short_oid ?? oid.slice(0, 7);
  const fileList = (files: string[]) => (files.length > 2 ? `${files.slice(0, 2).join(", ")}…` : files.join(", "));

  /** Squash groups, and the message typed or written for each (by head commit). */
  let groups = $derived(squashGroups(rows));
  let groupAt = $derived(new Map(groups.map((g) => [g.last, g])));
  let squashMessages = $state<Record<string, string>>({});
  /** The group being written, by head commit, and its request id. */
  let writing = $state<{ head: string; id: string | null } | null>(null);

  async function writeSquash(g: { head: number; members: number[] }) {
    const repo = repoStore.activeRepo;
    if (!repo || writing) return;
    const head = rows[g.head].oid;
    const oids = [head, ...g.members.map((m) => rows[m].oid)];
    const before = squashMessages[head] ?? "";
    writing = { head, id: null };
    let streamed = "";
    try {
      const message = await generateSquashMessage(
        repo.repoPath,
        oids,
        (t) => {
          streamed += t;
          squashMessages[head] = streamed.trimStart();
        },
        (id) => writing && (writing.id = id),
      );
      squashMessages[head] = message;
    } catch (e) {
      squashMessages[head] = before;
      if (!isCancelled(e)) toastStore.error(aiErrorMessage(e));
    } finally {
      writing = null;
    }
  }
  let problemText = $derived(
    problem === "first-squash" ? i18n.t.rebaseFirstSquash : problem === "needs-message" ? i18n.t.rebaseNeedsMessage : null,
  );

  function close() {
    if (writing?.id) aiStore.cancel(writing.id);
    uiStore.rebaseDialog = null;
  }

  function move(from: number, to: number) {
    rows = moveItem(rows, from, to);
  }

  function onDrop(to: number) {
    if (dragFrom !== null) move(dragFrom, to);
    dragFrom = null;
    dragOver = null;
  }

  async function start() {
    const repo = repoStore.activeRepo;
    if (!repo || !base || problem || running) return;
    running = true;
    try {
      const heads = new Set(groups.map((g) => rows[g.head].oid));
      const steps: RebaseStep[] = rows.map((r) => ({
        oid: r.oid,
        action: r.action,
        message: r.action === "reword" ? r.message : null,
        squash_message: heads.has(r.oid) ? squashMessages[r.oid]?.trim() || null : null,
      }));
      const result = await interactiveRebase(repo.repoPath, base.base, steps);
      close();
      await handleOperationResult(result, i18n.t.rebaseCompleted);
    } catch (e) {
      toastStore.error(String(e));
      await refreshRepo();
    } finally {
      running = false;
    }
  }

  const actionColor: Record<RebaseAction, string> = {
    pick: "text-text-primary",
    reword: "text-sky-300",
    edit: "text-amber-300",
    squash: "text-violet-300",
    fixup: "text-violet-300",
    drop: "text-diff-remove",
  };
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/50"
  onkeydown={(e) => e.key === "Escape" && close()}
>
  <div role="dialog" aria-label={i18n.t.interactiveRebase} class="flex max-h-[80vh] w-[720px] max-w-[95vw] flex-col rounded-lg border border-border bg-bg-secondary shadow-2xl">
    <div class="flex items-center gap-2 border-b border-border px-4 py-3">
      <GitCommitVertical size={16} class="text-accent" />
      <span class="text-sm font-semibold text-text-primary">{i18n.t.interactiveRebase}</span>
      {#if base}
        <span class="font-mono text-xs text-text-muted">{base.shortBase}..{repoStore.currentBranch ?? "HEAD"}</span>
      {/if}
      <div class="flex-1"></div>
      <button onclick={close} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary">
        <X size={14} />
      </button>
    </div>

    <div class="px-4 pt-3 text-xs text-text-muted">{i18n.t.rebaseHint}</div>

    <div class="min-h-[120px] flex-1 overflow-y-auto px-4 py-3">
      {#if loading}
        <div class="py-6 text-center text-xs text-text-muted">{i18n.t.loading}</div>
      {:else if loadError}
        <div class="rounded border border-diff-remove/40 bg-diff-remove-bg px-3 py-2 text-xs text-diff-remove">{loadError}</div>
      {:else if rows.length === 0}
        <div class="py-6 text-center text-xs text-text-muted">{i18n.t.rebaseNothingToDo}</div>
      {:else}
        <div class="overflow-hidden rounded border border-border">
          {#each rows as row, i (row.oid)}
            <div
              draggable="true"
              ondragstart={() => (dragFrom = i)}
              ondragover={(e) => { e.preventDefault(); dragOver = i; }}
              ondragleave={() => dragOver === i && (dragOver = null)}
              ondrop={() => onDrop(i)}
              ondragend={() => { dragFrom = null; dragOver = null; }}
              class="flex items-center gap-2 border-b border-border bg-bg-primary px-2 py-1.5 last:border-b-0"
              class:opacity-50={row.action === "drop" || dragFrom === i}
              class:drop-target={dragOver === i && dragFrom !== i}
            >
              <GripVertical size={14} class="shrink-0 cursor-grab text-text-muted" />
              <select
                bind:value={row.action}
                class="w-[96px] shrink-0 rounded border border-border bg-bg-secondary px-1 py-0.5 text-xs {actionColor[row.action]} focus:border-accent focus:outline-none"
              >
                {#each actions as a}
                  <option value={a.value}>{a.label()}</option>
                {/each}
              </select>
              <span class="shrink-0 font-mono text-xs text-accent">{row.commit.short_oid}</span>
              {#if row.action === "reword"}
                <input
                  bind:value={row.message}
                  class="min-w-0 flex-1 rounded border border-border bg-bg-secondary px-2 py-0.5 text-xs text-text-primary focus:border-accent focus:outline-none"
                />
              {:else}
                <span class="min-w-0 flex-1 truncate text-xs text-text-primary" class:line-through={row.action === "drop"}>
                  {row.commit.subject}
                </span>
              {/if}
              <span class="hidden w-[100px] shrink-0 truncate text-right text-[11px] text-text-muted sm:inline">{row.commit.author_name}</span>
              <div class="flex shrink-0 flex-col">
                <button disabled={i === 0} onclick={() => move(i, i - 1)} title={i18n.t.moveUp} class="text-text-muted hover:text-text-primary disabled:opacity-20"><ChevronUp size={12} /></button>
                <button disabled={i === rows.length - 1} onclick={() => move(i, i + 1)} title={i18n.t.moveDown} class="text-text-muted hover:text-text-primary disabled:opacity-20"><ChevronDown size={12} /></button>
              </div>
            </div>
            {#if risks.get(row.oid)}
              {@const risk = risks.get(row.oid)!}
              <div
                data-reorder-risk={row.commit.short_oid}
                title={risk.files.join(", ")}
                class="flex items-center gap-1.5 border-b border-border bg-yellow-400/5 px-3 py-1 text-[11px] text-yellow-400 last:border-b-0"
              >
                <AlertTriangle size={11} class="shrink-0" />
                {i18n.t.reorderRisk(shortOf(risk.before), fileList(risk.files))}
              </div>
            {/if}
            {#if groupAt.get(i)}
              {@const g = groupAt.get(i)!}
              {@const head = rows[g.head].oid}
              <div data-squash-group={rows[g.head].commit.short_oid} class="border-b border-border bg-violet-400/5 px-3 py-2 last:border-b-0">
                <div class="mb-1 flex items-center gap-1.5 text-[11px] text-violet-300">
                  <Combine size={11} />
                  <span class="flex-1">{i18n.t.squashCombinedMessage(rows[g.head].commit.short_oid, g.members.length + 1)}</span>
                  {#if writing?.head === head}
                    <AiWorking label={i18n.t.aiPrWriting} onstop={() => writing?.id && aiStore.cancel(writing.id)} size="xs" />
                  {:else}
                    <button
                      data-ai-squash
                      onclick={() => writeSquash(g)}
                      disabled={writing !== null || running}
                      title={i18n.t.aiSquashHint(aiStore.label())}
                      class="flex items-center gap-1 rounded border border-accent/50 px-1.5 py-0.5 text-accent hover:bg-accent/10 disabled:opacity-40"
                    ><Sparkles size={10} /> {i18n.t.aiPrGenerate}</button>
                  {/if}
                </div>
                <textarea
                  data-squash-message
                  value={squashMessages[head] ?? ""}
                  oninput={(e) => (squashMessages[head] = e.currentTarget.value)}
                  readonly={writing?.head === head}
                  class:ai-working={writing?.head === head}
                  rows="3"
                  placeholder={i18n.t.squashMessagePlaceholder}
                  class="w-full resize-y rounded border border-border bg-bg-secondary px-2 py-1 font-mono text-xs text-text-primary placeholder:font-sans placeholder:text-text-muted focus:border-accent focus:outline-none"
                ></textarea>
              </div>
            {/if}
          {/each}
        </div>
      {/if}
    </div>

    <div class="flex items-center gap-2 border-t border-border px-4 py-2">
      {#if problemText}
        <span class="text-xs text-yellow-400">{problemText}</span>
      {/if}
      <div class="flex-1"></div>
      <button onclick={close} class="rounded px-3 py-1.5 text-xs text-text-secondary hover:bg-bg-hover">{i18n.t.cancel}</button>
      <button
        onclick={start}
        disabled={running || writing !== null || loading || !!loadError || rows.length === 0 || !!problem}
        class="rounded bg-accent px-3 py-1.5 text-xs font-medium text-white hover:bg-accent-hover disabled:opacity-40"
      >
        {running ? i18n.t.rebasing : i18n.t.startRebase}
      </button>
    </div>
  </div>
</div>

<style>
  .drop-target {
    box-shadow: inset 0 2px 0 var(--color-accent);
  }
</style>
