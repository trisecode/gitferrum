<script lang="ts">
  import type { Issue } from "$lib/types";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { issueBranchName } from "$lib/utils/forge";
  import { open } from "@tauri-apps/plugin-shell";
  import { CircleDot, ExternalLink, GitBranchPlus } from "lucide-svelte";
  import ContextMenu from "../ContextMenu.svelte";
  import ContextMenuItem from "../ContextMenuItem.svelte";

  let issues = $derived(repoStore.activeRepo?.issues ?? []);
  let menu = $state<{ x: number; y: number; issue: Issue } | null>(null);

  function act(run: (issue: Issue) => unknown) {
    if (!menu) return;
    const issue = menu.issue;
    menu = null;
    run(issue);
  }

  /** New branch from HEAD, named after the issue (editable in the dialog). */
  function branchFor(issue: Issue) {
    uiStore.createBranch = { startPoint: "", label: "HEAD", name: issueBranchName(issue) };
  }
</script>

{#each issues as issue (issue.number)}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    data-issue={issue.number}
    oncontextmenu={(e) => { e.preventDefault(); menu = { x: e.clientX, y: e.clientY, issue }; }}
    title={`#${issue.number} ${issue.title}\n${issue.author}${issue.labels.length ? ` · ${issue.labels.join(", ")}` : ""}`}
    class="group/issue flex w-full items-center gap-2 px-4 py-1 text-sm text-text-primary transition-colors hover:bg-bg-hover"
  >
    <CircleDot size={14} class="shrink-0 text-diff-add" />
    <span class="shrink-0 text-xs text-text-muted">#{issue.number}</span>
    <span class="min-w-0 flex-1 truncate">{issue.title}</span>
    <button
      onclick={() => branchFor(issue)}
      title={i18n.t.issueCreateBranch}
      aria-label={i18n.t.issueCreateBranch}
      class="hidden shrink-0 rounded p-0.5 text-text-muted hover:text-accent group-hover/issue:block"
    >
      <GitBranchPlus size={12} />
    </button>
  </div>
{:else}
  <p class="px-4 py-2 text-xs text-text-muted">{i18n.t.noIssues}</p>
{/each}

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} onclose={() => (menu = null)}>
    <div class="max-w-[260px] truncate px-3 py-1 text-[11px] font-semibold text-text-primary">#{menu.issue.number} {menu.issue.title}</div>
    <div class="my-1 border-t border-border"></div>
    <ContextMenuItem label={i18n.t.issueCreateBranch} icon={GitBranchPlus} onclick={() => act(branchFor)} />
    <ContextMenuItem label={i18n.t.openInBrowser} icon={ExternalLink} onclick={() => act((i) => open(i.html_url))} />
  </ContextMenu>
{/if}
