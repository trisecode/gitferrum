<script lang="ts">
  import { untrack, onMount, tick } from "svelte";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { setUpFlow, startFlow, finishFlow } from "$lib/services/flow";
  import { flowBase, flowKindOf, flowTargets, FLOW_KINDS } from "$lib/utils/flow";
  import MergeForecast from "./MergeForecast.svelte";
  import type { FlowConfig, FlowKind } from "$lib/types";
  import { X, Workflow, Loader2, Check } from "lucide-svelte";

  /** Set up Git Flow, start a branch, or finish one. */
  let dialog = $derived(uiStore.flowDialog);
  let repo = $derived(repoStore.activeRepo);
  let locals = $derived((repo?.branches ?? []).filter((b) => b.kind === "localbranch").map((b) => b.name));

  const initial = untrack(() => repoStore.activeRepo?.flow?.config) ?? {
    main: "main",
    develop: "develop",
    feature: "feature/",
    release: "release/",
    hotfix: "hotfix/",
    version_tag: "",
  };
  let config = $state<FlowConfig>({ ...initial });
  let kind = $state<FlowKind>(untrack(() => (uiStore.flowDialog?.mode === "start" ? uiStore.flowDialog.kind : "feature")));
  let name = $state("");
  let tagMessage = $state("");
  let keep = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let nameInput = $state<HTMLInputElement | null>(null);

  let finishing = $derived.by(() => {
    if (dialog?.mode !== "finish") return null;
    const k = flowKindOf(initial, dialog.branch);
    return k ? { branch: dialog.branch, ...k } : null;
  });
  let tag = $derived(finishing && finishing.kind !== "feature" ? `${initial.version_tag}${finishing.name}` : null);

  const title = $derived(
    dialog?.mode === "init" ? i18n.t.flowSetup : dialog?.mode === "finish" ? i18n.t.flowFinish(dialog.branch) : i18n.t.flow,
  );
  const kindLabel = (k: FlowKind) => (k === "feature" ? i18n.t.flowFeature : k === "release" ? i18n.t.flowRelease : i18n.t.flowHotfix);

  onMount(async () => {
    if (untrack(() => tag)) tagMessage = untrack(() => tag) ?? "";
    await tick();
    nameInput?.focus();
  });

  function close() {
    if (!busy) uiStore.flowDialog = null;
  }

  async function submit(e?: Event) {
    e?.preventDefault();
    if (busy || !dialog) return;
    busy = true;
    error = null;
    try {
      if (dialog.mode === "init") await setUpFlow($state.snapshot(config));
      else if (dialog.mode === "start") {
        if (!name.trim()) return;
        await startFlow(kind, name.trim());
      } else if (finishing) {
        await finishFlow(finishing.branch, tag ? tagMessage : null, keep);
      }
      uiStore.flowDialog = null;
    } catch (err) {
      error = err instanceof Error ? err.message : String(err);
    } finally {
      busy = false;
    }
  }

  const field = "w-full rounded border border-border bg-bg-primary px-2 py-1 text-sm text-text-primary focus:border-accent focus:outline-none";
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" onkeydown={(e) => e.key === "Escape" && close()}>
  <div
    role="dialog"
    aria-label={title}
    data-flow-dialog={dialog?.mode}
    class="w-[460px] max-w-[95vw] rounded-lg border border-border bg-bg-secondary shadow-2xl"
  >
  <form onsubmit={submit} class="flex flex-col">
    <div class="flex items-center justify-between border-b border-border px-4 py-2">
      <div class="flex min-w-0 items-center gap-2">
        <Workflow size={16} class="shrink-0 text-accent" />
        <span class="truncate text-sm font-semibold text-text-primary">{title}</span>
      </div>
      <button type="button" onclick={close} aria-label={i18n.t.close} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary"><X size={14} /></button>
    </div>

    <div class="space-y-3 p-4 text-xs text-text-secondary">
      {#if dialog?.mode === "init"}
        <p>{i18n.t.flowSetupHint}</p>
        <div class="grid grid-cols-2 gap-3">
          <label class="space-y-1">
            <span>{i18n.t.flowMain}</span>
            <select bind:value={config.main} data-flow-main class={field}>
              {#each locals as b}<option value={b}>{b}</option>{/each}
            </select>
          </label>
          <label class="space-y-1">
            <span>{i18n.t.flowDevelop}</span>
            <input bind:value={config.develop} data-flow-develop class={field} />
          </label>
        </div>
        {#if config.develop.trim() && !locals.includes(config.develop.trim())}
          <p data-flow-develop-create class="text-text-muted">{i18n.t.flowDevelopCreate(config.develop.trim(), config.main)}</p>
        {/if}
        <div class="space-y-1">
          <span>{i18n.t.flowPrefixes}</span>
          <div class="grid grid-cols-3 gap-2">
            {#each FLOW_KINDS as k}
              <label class="space-y-0.5">
                <span class="text-[10px] text-text-muted">{kindLabel(k)}</span>
                <input bind:value={config[k]} data-flow-prefix={k} class="{field} font-mono" />
              </label>
            {/each}
          </div>
        </div>
        <label class="block space-y-1">
          <span>{i18n.t.flowVersionTag}</span>
          <input bind:value={config.version_tag} data-flow-version-tag placeholder={i18n.t.flowVersionTagHint} class="{field} font-mono" />
        </label>
      {:else if dialog?.mode === "start"}
        <div class="flex gap-1" role="radiogroup">
          {#each FLOW_KINDS as k}
            <button
              type="button"
              role="radio"
              aria-checked={kind === k}
              data-flow-kind={k}
              onclick={() => { kind = k; nameInput?.focus(); }}
              class="flex-1 rounded border px-2 py-1 text-xs {kind === k ? 'border-accent bg-accent/15 text-text-primary' : 'border-border hover:bg-bg-hover'}"
            >{kindLabel(k)}</button>
          {/each}
        </div>
        <label class="block space-y-1">
          <span>{kind === "feature" ? i18n.t.flowName : i18n.t.flowVersion}</span>
          <div class="flex items-center rounded border border-border bg-bg-primary focus-within:border-accent">
            <span class="pl-2 font-mono text-sm text-text-muted">{initial[kind]}</span>
            <input
              bind:this={nameInput}
              bind:value={name}
              data-flow-name
              placeholder={kind === "feature" ? "login" : "1.2.0"}
              class="min-w-0 flex-1 bg-transparent px-1 py-1 font-mono text-sm text-text-primary focus:outline-none"
            />
          </div>
        </label>
        <p class="text-text-muted">{i18n.t.flowFrom(flowBase(initial, kind))}</p>
      {:else if finishing}
        <ol data-flow-steps class="space-y-2">
          {#each flowTargets(initial, finishing.kind) as into, i}
            <li class="space-y-1">
              <div class="flex items-center gap-2 text-text-primary">
                <Check size={12} class="shrink-0 text-text-muted" />
                <span>{i18n.t.flowStepMerge(finishing.branch, into)}</span>
              </div>
              <div class="pl-5"><MergeForecast ours={into} theirs={finishing.branch} /></div>
            </li>
            {#if i === 0 && tag}
              <li class="flex items-center gap-2 text-text-primary"><Check size={12} class="shrink-0 text-text-muted" />{i18n.t.flowStepTag(tag)}</li>
            {/if}
          {/each}
          {#if !keep}
            <li class="flex items-center gap-2 text-text-primary"><Check size={12} class="shrink-0 text-text-muted" />{i18n.t.flowStepDelete(finishing.branch)}</li>
          {/if}
          <li class="flex items-center gap-2 text-text-primary"><Check size={12} class="shrink-0 text-text-muted" />{i18n.t.flowStepEnd(initial.develop)}</li>
        </ol>
        {#if tag}
          <label class="block space-y-1">
            <span>{i18n.t.flowTagMessage}</span>
            <input bind:this={nameInput} bind:value={tagMessage} data-flow-tag-message class={field} />
          </label>
        {/if}
        <label class="flex items-center gap-2">
          <input type="checkbox" bind:checked={keep} data-flow-keep class="accent-accent" />
          {i18n.t.flowKeep}
        </label>
      {/if}

      {#if error}
        <p data-flow-error class="text-diff-remove">{error}</p>
      {/if}
    </div>

    <div class="flex justify-end gap-2 border-t border-border px-4 py-2">
      <button type="button" onclick={close} disabled={busy} class="rounded px-3 py-1.5 text-sm text-text-secondary hover:bg-bg-hover disabled:opacity-40">{i18n.t.cancel}</button>
      <button
        type="submit"
        data-flow-submit
        disabled={busy || (dialog?.mode === "start" && !name.trim()) || (dialog?.mode === "finish" && !finishing)}
        class="flex items-center gap-1 rounded bg-accent px-3 py-1.5 text-sm font-medium text-white hover:bg-accent-hover disabled:opacity-40"
      >
        {#if busy}<Loader2 size={13} class="animate-spin" />{/if}
        {dialog?.mode === "init" ? i18n.t.flowSetup : dialog?.mode === "finish" ? i18n.t.flowFinishButton : i18n.t.flowStart}
      </button>
    </div>
  </form>
  </div>
</div>
