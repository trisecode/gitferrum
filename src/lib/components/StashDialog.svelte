<script lang="ts">
  import { stashSave } from "$lib/services/git";
  import { refreshRepo, refreshStashes } from "$lib/services/repo-actions";
  import { errorMessage } from "$lib/services/network";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { X, Archive } from "lucide-svelte";

  let message = $state("");
  let includeUntracked = $state(true);
  let paths = $derived(uiStore.stashDialog?.paths ?? []);
  let onlySelected = $state((uiStore.stashDialog?.paths.length ?? 0) > 0);
  let saving = $state(false);

  let untrackedCount = $derived(repoStore.status?.untracked.length ?? 0);

  function close() {
    uiStore.stashDialog = null;
  }

  async function save() {
    const repo = repoStore.activeRepo;
    if (!repo || saving) return;
    saving = true;
    try {
      await stashSave(repo.repoPath, message.trim() || null, includeUntracked, onlySelected ? paths : []);
      toastStore.success(i18n.t.stashSaved);
      close();
      await refreshRepo(repo);
      await refreshStashes(repo);
    } catch (e) {
      const msg = errorMessage(e);
      toastStore.error(msg.includes("No local changes") ? i18n.t.stashNothing : msg);
    } finally {
      saving = false;
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" onkeydown={(e) => e.key === "Escape" && close()}>
  <div role="dialog" aria-label={i18n.t.stashTitle} class="flex w-[420px] flex-col rounded-lg border border-border bg-bg-secondary shadow-2xl">
    <div class="flex items-center gap-2 border-b border-border px-4 py-2">
      <Archive size={14} class="text-accent" />
      <span class="flex-1 text-sm font-semibold text-text-primary">{i18n.t.stashTitle}</span>
      <button onclick={close} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary"><X size={14} /></button>
    </div>
    <div class="space-y-3 p-4">
      <div>
        <label for="stash-message" class="mb-1 block text-xs font-medium text-text-secondary">{i18n.t.stashMessage}</label>
        <!-- svelte-ignore a11y_autofocus -->
        <input
          id="stash-message"
          bind:value={message}
          onkeydown={(e) => e.key === "Enter" && save()}
          placeholder={i18n.t.stashMessagePlaceholder}
          autofocus
          class="w-full rounded border border-border bg-bg-primary px-3 py-2 text-sm text-text-primary placeholder:text-text-muted focus:border-accent focus:outline-none"
        />
      </div>
      <label class="flex cursor-pointer items-center gap-2 text-xs text-text-secondary">
        <input id="stash-untracked" type="checkbox" bind:checked={includeUntracked} class="accent-accent" />
        {i18n.t.stashIncludeUntracked(untrackedCount)}
      </label>
      {#if paths.length > 0}
        <label class="flex cursor-pointer items-start gap-2 text-xs text-text-secondary">
          <input id="stash-only-selected" type="checkbox" bind:checked={onlySelected} class="mt-0.5 accent-accent" />
          <span class="min-w-0">
            {i18n.t.stashOnlySelected(paths.length)}
            <span class="block truncate font-mono text-[11px] text-text-muted" title={paths.join("\n")}>{paths.join(", ")}</span>
          </span>
        </label>
      {/if}
      <p class="text-[11px] text-text-muted">{i18n.t.stashHint}</p>
    </div>
    <div class="flex justify-end gap-2 border-t border-border px-4 py-2">
      <button onclick={close} class="rounded px-3 py-1.5 text-xs text-text-secondary hover:bg-bg-hover">{i18n.t.cancel}</button>
      <button
        data-stash-save
        onclick={save}
        disabled={saving}
        class="rounded bg-accent px-3 py-1.5 text-xs font-medium text-white hover:bg-accent-hover disabled:opacity-40"
      >{i18n.t.stashSave}</button>
    </div>
  </div>
</div>
