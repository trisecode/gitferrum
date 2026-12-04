<script lang="ts">
  import type { PullRequest } from "$lib/types";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { loadPullRequests, checkoutPullRequestAction } from "$lib/services/repo-actions";
  import { forgeName } from "$lib/utils/forge";
  import { open } from "@tauri-apps/plugin-shell";
  import { GitPullRequest, GitPullRequestDraft, ExternalLink, Download, KeyRound, MessageSquareText } from "lucide-svelte";
  import ContextMenu from "../ContextMenu.svelte";
  import ContextMenuItem from "../ContextMenuItem.svelte";
  import CiBadge from "../CiBadge.svelte";

  let repo = $derived(repoStore.activeRepo);
  let menu = $state<{ x: number; y: number; pr: PullRequest } | null>(null);

  function openMenu(e: MouseEvent, pr: PullRequest) {
    e.preventDefault();
    menu = { x: e.clientX, y: e.clientY, pr };
  }

  function act(run: (pr: PullRequest) => unknown) {
    if (!menu) return;
    const pr = menu.pr;
    menu = null;
    run(pr);
  }

  /** Show the pull request in the detail pane. */
  function review(pr: PullRequest) {
    if (!repo) return;
    repo.prView = pr.number;
    repo.fileView = null;
    uiStore.changesPanelOpen = false;
    uiStore.detailPaneOpen = true;
  }
</script>

{#if repo?.forgeNeedsAuth}
  <button
    onclick={() => loadPullRequests(repo, { interactive: true })}
    class="flex w-full items-center gap-2 px-4 py-1 text-xs text-accent hover:bg-bg-hover"
  >
    <KeyRound size={13} /> {i18n.t.forgeSignIn(repo.forge ? forgeName(repo.forge.kind) : "")}
  </button>
{:else if repo?.pullRequests === null}
  <p class="px-4 py-1 text-xs text-text-muted">{i18n.t.loading}</p>
{:else}
  {#each repo?.pullRequests ?? [] as pr (pr.number)}
    <button
      data-pr={pr.number}
      onclick={() => review(pr)}
      oncontextmenu={(e) => openMenu(e, pr)}
      class="flex w-full items-center gap-2 px-4 py-1 text-left text-sm text-text-primary transition-colors hover:bg-bg-hover"
      class:bg-bg-tertiary={repo?.prView === pr.number && uiStore.detailPaneOpen}
      title={`#${pr.number} ${pr.title}\n${pr.author} · ${pr.head_ref} → ${pr.base_ref}`}
    >
      {#if pr.draft}
        <GitPullRequestDraft size={14} class="shrink-0 text-text-muted" />
      {:else}
        <GitPullRequest size={14} class="shrink-0 text-diff-add" />
      {/if}
      <span class="shrink-0 text-xs text-text-muted">#{pr.number}</span>
      <span class="min-w-0 flex-1 truncate">{pr.title}</span>
      <CiBadge status={pr.head_sha ? repo?.ci[pr.head_sha] : null} />
    </button>
  {:else}
    <p class="px-4 py-2 text-xs text-text-muted">{i18n.t.noPullRequests}</p>
  {/each}
{/if}

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} onclose={() => (menu = null)}>
    <div class="max-w-[260px] px-3 py-1 text-[11px] text-text-muted">
      <div class="truncate font-semibold text-text-primary">#{menu.pr.number} {menu.pr.title}</div>
      <div class="truncate">
        {menu.pr.author} · {menu.pr.head_ref} → {menu.pr.base_ref}
        {#if !menu.pr.same_repo && menu.pr.head_repo}({i18n.t.prFromFork(menu.pr.head_repo)}){/if}
      </div>
      {#if menu.pr.draft}<div>{i18n.t.draft}</div>{/if}
    </div>
    <div class="my-1 border-t border-border"></div>
    <ContextMenuItem label={i18n.t.openReview} icon={MessageSquareText} onclick={() => act(review)} />
    <ContextMenuItem label={i18n.t.checkoutPr} icon={Download} onclick={() => act(checkoutPullRequestAction)} />
    <ContextMenuItem label={i18n.t.openInBrowser} icon={ExternalLink} onclick={() => act((pr) => open(pr.html_url))} />
  </ContextMenu>
{/if}
