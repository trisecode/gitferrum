<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import type { PatchInfo } from "$lib/types";
  import { inspectPatch, applyPatch, type PatchSource } from "$lib/services/git";
  import { refreshRepo } from "$lib/services/repo-actions";
  import { errorMessage } from "$lib/services/network";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { X, FileCode, FolderOpen, Check, AlertTriangle, GitCommitVertical, Loader2 } from "lucide-svelte";

  let file = $state<string | null>(null);
  let text = $state("");
  let info = $state<PatchInfo | null>(null);
  let error = $state<string | null>(null);
  let checking = $state(false);
  let applying = $state(false);

  let source = $derived<PatchSource | null>(file ? { path: file } : text.trim() ? { text } : null);

  // Read the patch again whenever its source changes (pasted text: once typing stops).
  let seq = 0;
  $effect(() => {
    const src = source;
    const repo = repoStore.activeRepo;
    info = null;
    error = null;
    if (!src || !repo) return;
    const mine = ++seq;
    checking = true;
    const timer = setTimeout(
      () =>
        inspectPatch(repo.repoPath, src)
          .then((i) => mine === seq && (info = i))
          .catch((e) => mine === seq && (error = errorMessage(e)))
          .finally(() => mine === seq && (checking = false)),
      "path" in src ? 0 : 300,
    );
    return () => clearTimeout(timer);
  });

  async function chooseFile() {
    const picked = await open({
      multiple: false,
      directory: false,
      filters: [{ name: "Patch", extensions: ["patch", "diff", "mbox", "eml", "txt"] }],
    });
    const path = typeof picked === "string" ? picked : null;
    if (path) {
      file = path;
      text = "";
    }
  }

  function close() {
    uiStore.applyPatchOpen = false;
  }

  async function apply(asCommits: boolean) {
    const repo = repoStore.activeRepo;
    if (!repo || !source || applying) return;
    applying = true;
    try {
      await applyPatch(repo.repoPath, source, asCommits);
      toastStore.success(asCommits ? i18n.t.patchAppliedCommits(info?.commits.length ?? 1) : i18n.t.patchAppliedWorkingCopy);
      close();
    } catch (e) {
      toastStore.error(errorMessage(e));
    } finally {
      applying = false;
      await refreshRepo(repo);
    }
  }

  let fileName = $derived(file?.split(/[\\/]/).pop() ?? "");
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" onkeydown={(e) => e.key === "Escape" && close()}>
  <div role="dialog" aria-label={i18n.t.applyPatchTitle} class="flex max-h-[85vh] w-[560px] max-w-[95vw] flex-col rounded-lg border border-border bg-bg-secondary shadow-2xl">
    <div class="flex items-center gap-2 border-b border-border px-4 py-2">
      <FileCode size={14} class="text-accent" />
      <span class="flex-1 text-sm font-semibold text-text-primary">{i18n.t.applyPatchTitle}</span>
      <button onclick={close} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary"><X size={14} /></button>
    </div>

    <div class="min-h-0 flex-1 space-y-3 overflow-y-auto p-4">
      <div class="flex items-center gap-2">
        <button
          data-patch-choose
          onclick={chooseFile}
          class="flex shrink-0 items-center gap-1.5 rounded border border-border px-2.5 py-1 text-xs text-text-secondary hover:bg-bg-hover hover:text-text-primary"
        ><FolderOpen size={12} /> {i18n.t.choosePatchFile}</button>
        {#if file}
          <span data-patch-file class="min-w-0 flex-1 truncate font-mono text-xs text-text-primary" title={file}>{fileName}</span>
          <button onclick={() => (file = null)} title={i18n.t.close} aria-label={i18n.t.close} class="rounded p-0.5 text-text-muted hover:text-text-primary"><X size={12} /></button>
        {:else}
          <span class="text-xs text-text-muted">{i18n.t.orPastePatch}</span>
        {/if}
      </div>
      {#if !file}
        <textarea
          data-patch-text
          bind:value={text}
          rows="8"
          spellcheck="false"
          placeholder={"diff --git a/… b/…\n--- a/…\n+++ b/…"}
          class="w-full resize-y rounded border border-border bg-bg-primary px-2 py-1.5 font-mono text-xs text-text-primary placeholder:text-text-muted focus:border-accent focus:outline-none"
        ></textarea>
      {/if}

      {#if checking}
        <div class="flex items-center gap-1.5 text-xs text-text-muted"><Loader2 size={12} class="animate-spin" /> {i18n.t.checkingPatch}</div>
      {:else if error}
        <p class="whitespace-pre-wrap text-xs text-diff-remove">{error}</p>
      {:else if info}
        <div data-patch-info class="space-y-2">
          {#if info.applies}
            <div data-patch-applies class="flex items-center gap-1.5 text-xs text-diff-add"><Check size={12} /> {i18n.t.patchApplies}</div>
          {:else}
            <div data-patch-conflicts class="rounded border border-yellow-400/40 bg-yellow-400/5 px-2 py-1.5 text-xs text-yellow-400">
              <div class="flex items-center gap-1.5"><AlertTriangle size={12} class="shrink-0" /> {i18n.t.patchMayConflict}</div>
              {#if info.problem}<p class="mt-1 whitespace-pre-wrap font-mono text-[11px] text-text-muted">{info.problem}</p>{/if}
            </div>
          {/if}
          {#if info.commits.length > 0}
            <div>
              <div class="mb-1 text-[11px] font-medium text-text-muted">{i18n.t.patchCommits(info.commits.length)}</div>
              <div class="rounded border border-border">
                {#each info.commits as c}
                  <div data-patch-commit class="flex items-center gap-1.5 border-b border-border px-2 py-1 text-xs text-text-primary last:border-b-0">
                    <GitCommitVertical size={12} class="shrink-0 text-text-muted" /><span class="truncate">{c}</span>
                  </div>
                {/each}
              </div>
            </div>
          {/if}
          <div>
            <div class="mb-1 text-[11px] font-medium text-text-muted">{i18n.t.patchFiles(info.files.length)}</div>
            <div class="max-h-40 overflow-y-auto rounded border border-border">
              {#each info.files as f}
                <div data-patch-path={f.path} class="flex items-center gap-2 border-b border-border px-2 py-1 font-mono text-xs last:border-b-0">
                  <span class="min-w-0 flex-1 truncate text-text-primary">{f.path}</span>
                  <span class="shrink-0 text-diff-add">+{f.added}</span>
                  <span class="shrink-0 text-diff-remove">-{f.removed}</span>
                </div>
              {/each}
            </div>
          </div>
          {#if info.commits.length > 0}
            <p class="text-[11px] text-text-muted">{i18n.t.patchAsCommitsHint}</p>
          {/if}
        </div>
      {/if}
    </div>

    <div class="flex items-center gap-2 border-t border-border px-4 py-2">
      <div class="flex-1"></div>
      <button onclick={close} class="rounded px-3 py-1.5 text-xs text-text-secondary hover:bg-bg-hover">{i18n.t.cancel}</button>
      <button
        data-patch-apply-wc
        onclick={() => apply(false)}
        disabled={!info || applying}
        title={i18n.t.patchToWorkingCopyHint}
        class="rounded border border-border px-3 py-1.5 text-xs text-text-primary hover:bg-bg-hover disabled:opacity-40"
      >{i18n.t.patchToWorkingCopy}</button>
      {#if info && info.commits.length > 0}
        <button
          data-patch-apply-commits
          onclick={() => apply(true)}
          disabled={applying}
          class="rounded bg-accent px-3 py-1.5 text-xs font-medium text-white hover:bg-accent-hover disabled:opacity-40"
        >{i18n.t.patchAsCommits(info.commits.length)}</button>
      {/if}
    </div>
  </div>
</div>
