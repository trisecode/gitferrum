<script lang="ts">
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { gitAction } from "$lib/services/git";
  import { refreshRepo } from "$lib/services/repo-actions";
  import { openFlowFinish } from "$lib/services/flow";
  import { flowBranches, FLOW_KINDS } from "$lib/utils/flow";
  import type { FlowKind } from "$lib/types";
  import { GitBranch, FlagTriangleRight, TriangleAlert } from "lucide-svelte";

  /** Git Flow branches in progress, each with a Finish button. */
  let repo = $derived(repoStore.activeRepo);
  let flow = $derived(repo?.flow);
  let locals = $derived((repo?.branches ?? []).filter((b) => b.kind === "localbranch").map((b) => b.name));
  let groups = $derived(flow?.initialized ? flowBranches(flow.config, locals) : null);
  let paused = $derived(repo?.flowPaused && locals.includes(repo.flowPaused) ? repo.flowPaused : null);

  const heading = (k: FlowKind) => (k === "feature" ? i18n.t.flowFeatures : k === "release" ? i18n.t.flowReleases : i18n.t.flowHotfixes);

  async function checkout(branch: string) {
    const r = repoStore.activeRepo;
    if (!r) return;
    try {
      await gitAction(r.repoPath, "checkout", { branch });
      await refreshRepo();
    } catch (e) {
      r.error = String(e);
    }
  }
</script>

{#if flow && !flow.initialized}
  <button
    onclick={() => (uiStore.flowDialog = { mode: "init" })}
    data-flow-setup
    class="mx-3 my-1 w-[calc(100%-1.5rem)] rounded border border-dashed border-border px-2 py-1 text-xs text-text-secondary hover:border-accent hover:text-text-primary"
  >{i18n.t.flowSetup}</button>
{:else if groups}
  {#if paused}
    <div data-flow-paused class="mx-2 my-1 flex items-center gap-1.5 rounded bg-yellow-500/10 px-2 py-1 text-[11px] text-yellow-300">
      <TriangleAlert size={11} class="shrink-0" />
      <span class="min-w-0 flex-1 truncate" title={i18n.t.flowPaused(paused)}>{i18n.t.flowPaused(paused)}</span>
      <button onclick={() => openFlowFinish(paused)} data-flow-continue class="shrink-0 rounded px-1 hover:bg-yellow-500/20">{i18n.t.flowContinue}</button>
    </div>
  {/if}
  {#each FLOW_KINDS as kind}
    {#if groups[kind].length > 0}
      <div class="px-4 pt-1 text-[10px] uppercase tracking-wider text-text-muted">{heading(kind)}</div>
      {#each groups[kind] as branch (branch)}
        {@const head = branch === repoStore.currentBranch}
        <div data-flow-branch={branch} class="group/flow relative flex items-center">
          <button
            ondblclick={() => checkout(branch)}
            class="flex min-w-0 flex-1 items-center gap-2 py-1 pl-4 pr-16 text-sm hover:bg-bg-hover"
            class:text-accent={head}
            class:text-text-primary={!head}
          >
            <GitBranch size={14} class={head ? "text-accent" : "text-text-muted"} />
            <span class="truncate" title={branch}>{branch.slice(flow!.config[kind].length)}</span>
          </button>
          <button
            onclick={() => openFlowFinish(branch)}
            data-flow-finish={branch}
            title={i18n.t.flowFinish(branch)}
            class="invisible absolute right-2 flex items-center gap-1 rounded px-1 py-0.5 text-[11px] text-text-muted hover:bg-bg-tertiary hover:text-text-primary group-hover/flow:visible group-focus-within/flow:visible"
          ><FlagTriangleRight size={11} />{i18n.t.flowFinishButton}</button>
        </div>
      {/each}
    {/if}
  {/each}
  {#if FLOW_KINDS.every((k) => groups[k].length === 0)}
    <p class="px-4 py-1 text-xs text-text-muted">{i18n.t.flowNone}</p>
  {/if}
{/if}
