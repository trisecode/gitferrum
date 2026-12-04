<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { addWorktree } from "$lib/services/git";
  import { refreshRepo, openAndLoadRepo } from "$lib/services/repo-actions";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { X, FolderTree, FolderOpen } from "lucide-svelte";

  let repo = $derived(repoStore.activeRepo);
  /** Branches not checked out in any worktree. */
  let freeBranches = $derived.by(() => {
    const busy = new Set(repo?.worktrees.map((w) => w.branch).filter(Boolean));
    return (repo?.branches ?? []).filter((b) => b.kind === "localbranch" && !busy.has(b.name)).map((b) => b.name);
  });

  let mode = $state<"new" | "existing">("new");
  let branch = $state("");
  let existing = $state("");
  let folder = $state("");
  let folderTouched = $state(false);
  let openAfter = $state(true);
  let busy = $state(false);

  const start = uiStore.addWorktree?.start ?? "";

  // Suggest <parent>/<repo>-<branch> until the user picks a folder.
  $effect(() => {
    if (folderTouched || !repo) return;
    const name = (mode === "new" ? branch : existing).trim().replace(/[/\\\s]+/g, "-");
    const base = repo.repoPath.replace(/\/+$/, "");
    folder = name ? `${base}-${name}` : "";
  });

  async function choose() {
    const picked = await open({ directory: true, multiple: false });
    const path = typeof picked === "string" ? picked : picked?.[0];
    if (path) {
      folder = path;
      folderTouched = true;
    }
  }

  function close() {
    uiStore.addWorktree = null;
  }

  let valid = $derived(!!folder.trim() && (mode === "new" ? !!branch.trim() : !!existing));

  async function create() {
    if (!repo || !valid || busy) return;
    busy = true;
    const path = folder.trim();
    try {
      if (mode === "new") await addWorktree(repo.repoPath, path, branch.trim(), start || null);
      else await addWorktree(repo.repoPath, path, null, existing);
      toastStore.success(i18n.t.worktreeAdded(path));
      close();
      await refreshRepo(repo);
      if (openAfter) await openAndLoadRepo(path);
    } catch (e) {
      toastStore.error(String(e));
    } finally {
      busy = false;
    }
  }

  const input =
    "w-full rounded border border-border bg-bg-primary px-3 py-2 text-sm text-text-primary placeholder:text-text-muted focus:border-accent focus:outline-none";
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" onkeydown={(e) => e.key === "Escape" && close()}>
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    role="dialog"
    aria-label={i18n.t.addWorktree}
    tabindex="-1"
    class="flex w-[460px] flex-col rounded-lg border border-border bg-bg-secondary shadow-2xl"
    onclick={(e) => e.stopPropagation()}
  >
    <div class="flex items-center justify-between border-b border-border px-4 py-2">
      <span class="text-sm font-semibold text-text-primary">{i18n.t.addWorktree}</span>
      <button onclick={close} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary"><X size={14} /></button>
    </div>

    <div class="space-y-3 p-4">
      <div class="flex gap-4 text-xs text-text-secondary">
        <label class="flex cursor-pointer items-center gap-1.5">
          <input type="radio" bind:group={mode} value="new" class="accent-accent" />
          {i18n.t.worktreeCreateBranch}
        </label>
        <label class="flex cursor-pointer items-center gap-1.5">
          <input type="radio" bind:group={mode} value="existing" class="accent-accent" disabled={freeBranches.length === 0} />
          {i18n.t.worktreeUseExisting}
        </label>
      </div>

      {#if mode === "new"}
        <div>
          <label for="wt-branch" class="mb-1 block text-xs font-medium text-text-secondary">{i18n.t.worktreeBranchName}</label>
          <!-- svelte-ignore a11y_autofocus -->
          <input id="wt-branch" bind:value={branch} placeholder="feature/x" class={input} autofocus />
          {#if start}
            <p class="mt-1 text-xs text-text-muted">Commit: <span class="font-mono text-accent">{start.slice(0, 7)}</span></p>
          {/if}
        </div>
      {:else}
        <div>
          <label for="wt-existing" class="mb-1 block text-xs font-medium text-text-secondary">{i18n.t.worktreeBranch}</label>
          <select id="wt-existing" bind:value={existing} class={input}>
            <option value="" disabled></option>
            {#each freeBranches as b}
              <option value={b}>{b}</option>
            {/each}
          </select>
        </div>
      {/if}

      <div>
        <label for="wt-folder" class="mb-1 block text-xs font-medium text-text-secondary">{i18n.t.worktreeFolder}</label>
        <div class="flex gap-2">
          <input
            id="wt-folder"
            value={folder}
            oninput={(e) => { folder = e.currentTarget.value; folderTouched = true; }}
            class="{input} font-mono text-xs"
          />
          <button onclick={choose} class="inline-flex shrink-0 items-center gap-1 rounded border border-border px-2 text-xs text-text-primary hover:bg-bg-hover">
            <FolderOpen size={12} />
            {i18n.t.chooseFolder}
          </button>
        </div>
        <p class="mt-1 text-[11px] text-text-muted">{i18n.t.worktreeFolderHint}</p>
      </div>

      <label class="flex cursor-pointer items-center gap-2 text-xs text-text-secondary">
        <input type="checkbox" bind:checked={openAfter} class="accent-accent h-3 w-3" />
        {i18n.t.openAfterCreate}
      </label>
    </div>

    <div class="flex items-center justify-end gap-2 border-t border-border px-4 py-2">
      <button onclick={close} class="rounded px-3 py-1.5 text-sm text-text-secondary hover:bg-bg-hover">{i18n.t.cancel}</button>
      <button
        onclick={create}
        disabled={!valid || busy}
        class="inline-flex items-center gap-1 rounded bg-accent px-3 py-1.5 text-sm font-medium text-white hover:bg-accent-hover disabled:opacity-50"
      >
        <FolderTree size={14} />
        {i18n.t.create}
      </button>
    </div>
  </div>
</div>
