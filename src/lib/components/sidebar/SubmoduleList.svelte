<script lang="ts">
  import { repoStore } from "$lib/stores/repo.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { openSubmodule, updateSubmodulesAction, confirmRemoveSubmodule } from "$lib/services/repo-tools";
  import type { Submodule } from "$lib/types";
  import { Package, ExternalLink, Download, Trash2, Copy } from "lucide-svelte";
  import ContextMenu from "../ContextMenu.svelte";
  import ContextMenuItem from "../ContextMenuItem.svelte";

  let submodules = $derived(repoStore.activeRepo?.submodules ?? []);
  let menu = $state<{ x: number; y: number; sub: Submodule } | null>(null);

  const statusLabel = (s: Submodule) =>
    s.status === "uninitialized"
      ? i18n.t.subUninitialized
      : s.status === "modified"
        ? i18n.t.subModified
        : s.status === "conflict"
          ? i18n.t.subConflict
          : i18n.t.subOk;

  const dot = (s: Submodule) =>
    s.status === "conflict"
      ? "bg-diff-remove"
      : s.status === "modified" || s.dirty
        ? "bg-yellow-400"
        : s.status === "uninitialized"
          ? "bg-text-muted"
          : "bg-diff-add";

  /** Runs before closing: the menu's item is read from `menu`. */
  function run(fn: () => unknown) {
    fn();
    menu = null;
  }
</script>

{#each submodules as sub (sub.path)}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    data-submodule={sub.path}
    data-status={sub.status}
    oncontextmenu={(e) => { e.preventDefault(); menu = { x: e.clientX, y: e.clientY, sub }; }}
    ondblclick={() => sub.status !== "uninitialized" && openSubmodule(sub.path)}
    title="{sub.url}{sub.head ? `\n${sub.head.slice(0, 10)}` : ''}\n{statusLabel(sub)}{sub.dirty ? ` · ${i18n.t.subDirty}` : ''}"
    class="group/sub flex w-full items-center gap-2 px-4 py-1 text-sm text-text-primary transition-colors hover:bg-bg-hover"
  >
    <Package size={14} class="shrink-0 text-text-muted" />
    <span class="min-w-0 flex-1 truncate">{sub.path}</span>
    <span class="h-1.5 w-1.5 shrink-0 rounded-full {dot(sub)}" aria-label={statusLabel(sub)}></span>
    {#if sub.status === "uninitialized" || sub.status === "modified"}
      <button
        onclick={() => updateSubmodulesAction([sub.path])}
        title={i18n.t.updateSubmodule}
        aria-label={i18n.t.updateSubmodule}
        class="hidden shrink-0 rounded p-0.5 text-text-muted hover:text-accent group-hover/sub:block"
      >
        <Download size={12} />
      </button>
    {/if}
  </div>
{/each}

{#if menu}
  {@const sub = menu.sub}
  <ContextMenu x={menu.x} y={menu.y} onclose={() => (menu = null)}>
    <div class="max-w-[260px] truncate px-3 py-1 text-[10px] font-semibold tracking-wider text-text-muted">{sub.path} · {statusLabel(sub)}</div>
    <div class="my-1 border-t border-border"></div>
    {#if sub.status !== "uninitialized"}
      <ContextMenuItem label={i18n.t.openSubmodule} icon={ExternalLink} onclick={() => run(() => openSubmodule(sub.path))} />
    {/if}
    <ContextMenuItem label={i18n.t.updateSubmodule} icon={Download} onclick={() => run(() => updateSubmodulesAction([sub.path]))} />
    <ContextMenuItem label={i18n.t.copySha} icon={Copy} onclick={() => run(() => sub.head && navigator.clipboard.writeText(sub.head))} />
    <div class="my-1 border-t border-border"></div>
    <ContextMenuItem label={i18n.t.removeSubmodule} icon={Trash2} onclick={() => run(() => confirmRemoveSubmodule(sub.path))} danger />
  </ContextMenu>
{/if}
