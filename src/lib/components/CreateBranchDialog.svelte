<script lang="ts">
  import { gitAction } from "$lib/services/git";
  import { refreshRepo } from "$lib/services/repo-actions";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { X, GitBranchPlus } from "lucide-svelte";

  // Suggested name (e.g. from an issue), editable.
  let name = $state(uiStore.createBranch?.name ?? "");
  let checkout = $state(true);
  let isCreating = $state(false);

  function close() {
    uiStore.createBranch = null;
  }

  async function handleCreate() {
    const info = uiStore.createBranch;
    const repo = repoStore.activeRepo;
    const branch = name.trim();
    if (!info || !repo || !branch || isCreating) return;

    isCreating = true;
    try {
      await gitAction(repo.repoPath, "create_branch", { name: branch, startPoint: info.startPoint, checkout });
      await refreshRepo();
      toastStore.success(i18n.t.branchCreated(branch));
      close();
    } catch (e) {
      toastStore.error(String(e));
    } finally {
      isCreating = false;
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/50"
  onkeydown={(e) => e.key === "Escape" && close()}
>
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    role="dialog"
    aria-label={i18n.t.createBranchTitle}
    tabindex="-1"
    class="w-[420px] rounded-lg border border-border bg-bg-secondary shadow-2xl flex flex-col"
    onclick={(e) => e.stopPropagation()}
  >
    <div class="flex items-center justify-between border-b border-border px-4 py-2">
      <span class="text-sm font-semibold text-text-primary">{i18n.t.createBranchTitle}</span>
      <button onclick={close} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary">
        <X size={14} />
      </button>
    </div>

    <div class="p-4 space-y-3">
      {#if uiStore.createBranch}
        <p class="text-xs text-text-muted">Commit: <span class="font-mono text-accent">{uiStore.createBranch.label}</span></p>
      {/if}
      <div>
        <label for="branch-name" class="block text-xs font-medium text-text-secondary mb-1">{i18n.t.newBranchNameLabel}</label>
        <!-- svelte-ignore a11y_autofocus -->
        <input
          id="branch-name"
          bind:value={name}
          onkeydown={(e) => e.key === "Enter" && handleCreate()}
          placeholder="feature/my-change"
          class="w-full rounded border border-border bg-bg-primary px-3 py-2 text-sm text-text-primary placeholder:text-text-muted focus:border-accent focus:outline-none"
          autofocus
        />
      </div>
      <label class="flex items-center gap-2 text-xs text-text-secondary cursor-pointer">
        <input type="checkbox" bind:checked={checkout} class="accent-accent h-3 w-3" />
        {i18n.t.checkoutAfterCreate}
      </label>
    </div>

    <div class="flex items-center justify-end gap-2 border-t border-border px-4 py-2">
      <button onclick={close} class="rounded px-3 py-1.5 text-sm text-text-secondary hover:bg-bg-hover">{i18n.t.cancel}</button>
      <button
        onclick={handleCreate}
        disabled={!name.trim() || isCreating}
        class="inline-flex items-center gap-1 rounded bg-accent px-3 py-1.5 text-sm font-medium text-white hover:bg-accent-hover disabled:opacity-50"
      >
        <GitBranchPlus size={14} />
        {i18n.t.create}
      </button>
    </div>
  </div>
</div>
