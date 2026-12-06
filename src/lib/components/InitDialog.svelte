<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { initAndOpenRepo } from "$lib/services/repo-actions";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { X, FolderPlus, FolderOpen } from "lucide-svelte";

  let name = $state("");
  let parent = $state("");
  let branch = $state("main");
  let readme = $state(true);
  let creating = $state(false);

  /** The folder the repository goes in: the name inside the folder picked. */
  let target = $derived.by(() => {
    const base = parent.trim().replace(/[\\/]+$/, "");
    const n = name.trim();
    if (!base) return "";
    if (!n) return base;
    const sep = base.includes("\\") && !base.includes("/") ? "\\" : "/";
    return `${base}${sep}${n}`;
  });
  let badName = $derived(/[\\/]/.test(name) || name.trim() === "." || name.trim() === "..");
  let canCreate = $derived(!!target && !badName && !!branch.trim() && !creating);

  async function pickParent() {
    const selected = await open({ directory: true, multiple: false });
    if (!selected) return;
    const path = typeof selected === "string" ? selected : selected[0];
    if (path) parent = path;
  }

  async function create() {
    if (!canCreate) return;
    creating = true;
    const ok = await initAndOpenRepo(target, branch.trim(), readme);
    creating = false;
    // On failure the dialog stays open with what was typed.
    if (ok) uiStore.initDialogOpen = false;
  }

  function close() {
    if (!creating) uiStore.initDialogOpen = false;
  }

  const field =
    "w-full rounded border border-border bg-bg-primary px-3 py-2 text-sm text-text-primary placeholder:text-text-muted focus:border-accent focus:outline-none";
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  data-init-dialog
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/50"
  onkeydown={(e) => {
    if (e.key === "Escape") close();
    else if (e.key === "Enter" && (e.target as HTMLElement).tagName === "INPUT") create();
  }}
>
  <div role="dialog" aria-label={i18n.t.newRepository} class="flex w-[520px] flex-col rounded-lg border border-border bg-bg-secondary shadow-2xl">
    <div class="flex items-center justify-between border-b border-border px-4 py-2">
      <span class="text-sm font-semibold text-text-primary">{i18n.t.newRepository}</span>
      <button onclick={close} disabled={creating} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary">
        <X size={14} />
      </button>
    </div>

    <div class="space-y-3 p-4">
      <div>
        <label for="init-parent" class="mb-1 block text-xs font-medium text-text-secondary">{i18n.t.initParent}</label>
        <div class="flex gap-2">
          <input id="init-parent" bind:value={parent} class="{field} flex-1" placeholder={i18n.t.destPlaceholder} />
          <button
            onclick={pickParent}
            data-init-browse
            class="rounded border border-border bg-bg-primary px-3 py-2 text-text-secondary hover:bg-bg-hover hover:text-text-primary"
            title={i18n.t.browse}
          >
            <FolderOpen size={16} />
          </button>
        </div>
      </div>
      <div>
        <label for="init-name" class="mb-1 block text-xs font-medium text-text-secondary">{i18n.t.initName}</label>
        <input id="init-name" bind:value={name} class={field} class:border-diff-remove={badName} placeholder={i18n.t.initNamePlaceholder} />
      </div>
      <div>
        <label for="init-branch" class="mb-1 block text-xs font-medium text-text-secondary">{i18n.t.initBranch}</label>
        <input id="init-branch" bind:value={branch} class="{field} font-mono" />
      </div>
      <label class="flex items-center gap-2 text-sm text-text-primary">
        <input type="checkbox" bind:checked={readme} data-init-readme />
        {i18n.t.initReadme}
      </label>
      {#if target}
        <p data-init-target class="break-all text-xs text-text-muted">
          {i18n.t.initWillCreate} <span class="font-mono text-text-secondary">{target}</span>
        </p>
      {/if}
    </div>

    <div class="flex items-center justify-end gap-2 border-t border-border px-4 py-2">
      <button onclick={close} disabled={creating} class="rounded px-3 py-1.5 text-sm text-text-secondary hover:bg-bg-hover disabled:opacity-40">{i18n.t.cancel}</button>
      <button
        onclick={create}
        disabled={!canCreate}
        data-init-create
        class="inline-flex items-center gap-1 rounded bg-accent px-3 py-1.5 text-sm font-medium text-white hover:bg-accent-hover disabled:opacity-50"
      >
        <FolderPlus size={14} />
        {creating ? i18n.t.initCreating : i18n.t.initCreate}
      </button>
    </div>
  </div>
</div>
