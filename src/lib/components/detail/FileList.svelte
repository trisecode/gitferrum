<script lang="ts">
  import type { DiffStats, FileDiff } from "$lib/types";
  import { FilePlus, FileEdit, FileX, FileSymlink, Copy, History, ScanEye, SquarePen, FolderSearch } from "lucide-svelte";
  import { openFileInEditor, revealInFileManager, revealLabel } from "$lib/services/tools";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { openFileView } from "$lib/services/repo-actions";
  import ContextMenu from "../ContextMenu.svelte";
  import ContextMenuItem from "../ContextMenuItem.svelte";

  import { i18n } from "$lib/stores/i18n.svelte";

  let { files, stats }: { files: FileDiff[]; stats: DiffStats } = $props();

  let menu = $state<{ x: number; y: number; file: FileDiff } | null>(null);

  function show(mode: "history" | "blame") {
    if (!menu) return;
    const file = menu.file;
    menu = null;
    // Blame as of the selected commit; history always from the tip.
    const rev = mode === "blame" ? (repoStore.selectedCommit?.oid ?? null) : null;
    openFileView({ mode, path: file.path, rev });
  }

  function statusIcon(status: string): any {
    switch (status) {
      case "added": return FilePlus;
      case "deleted": return FileX;
      case "renamed": return FileSymlink;
      case "copied": return Copy;
      default: return FileEdit;
    }
  }

  function statusColor(status: string): string {
    switch (status) {
      case "added": return "text-diff-add";
      case "deleted": return "text-diff-remove";
      case "renamed": return "text-blue-400";
      default: return "text-yellow-400";
    }
  }
</script>

<div class="border-b border-border p-3">
  <div class="mb-2 text-xs text-text-muted">
    {i18n.t.filesChanged(stats.files_changed)},
    <span class="text-diff-add">+{stats.insertions}</span>
    <span class="text-diff-remove">-{stats.deletions}</span>
  </div>

  <div class="space-y-0.5">
    {#each files as file}
      {@const Icon = statusIcon(file.status)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="flex items-center gap-2 rounded px-1 py-0.5 text-xs hover:bg-bg-hover"
        oncontextmenu={(e) => {
          e.preventDefault();
          menu = { x: e.clientX, y: e.clientY, file };
        }}
      >
        <Icon size={12} class={statusColor(file.status)} />
        <span class="truncate text-text-primary" title={file.old_path ? `${file.old_path} → ${file.path}` : file.path}>
          {#if file.old_path}<span class="text-text-muted">{file.old_path} → </span>{/if}{file.path}
        </span>
        {#if file.is_binary}
          <span class="text-text-muted">{i18n.t.binary}</span>
        {/if}
      </div>
    {/each}
  </div>
</div>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} onclose={() => (menu = null)}>
    <ContextMenuItem label={i18n.t.fileHistory} icon={History} onclick={() => show("history")} />
    {#if menu.file.status !== "deleted"}
      <ContextMenuItem label={i18n.t.blameAtCommit} icon={ScanEye} onclick={() => show("blame")} />
    {/if}
    <!-- The file as it is now in the working copy, if it is there. -->
    {@const path = menu.file.path}
    <div class="my-1 border-t border-border"></div>
    <ContextMenuItem label={i18n.t.openInEditor} icon={SquarePen} onclick={() => (openFileInEditor(path), (menu = null))} />
    <ContextMenuItem label={revealLabel()} icon={FolderSearch} onclick={() => (revealInFileManager(path), (menu = null))} />
  </ContextMenu>
{/if}
