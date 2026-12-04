<script lang="ts">
  import { repoStore } from "$lib/stores/repo.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { forgePullRequestDetail, forgeSubmitReview, forgeAddComment } from "$lib/services/git";
  import { withNetwork, CANCELLED, errorMessage } from "$lib/services/network";
  import { checkoutPullRequestAction } from "$lib/services/repo-actions";
  import { relativeTime } from "$lib/utils/time";
  import { ciColor } from "$lib/utils/forge";
  import type { PrDetail, ReviewEvent } from "$lib/types";
  import { open } from "@tauri-apps/plugin-shell";
  import { untrack } from "svelte";
  import CiBadge from "../CiBadge.svelte";
  import {
    GitPullRequest, ExternalLink, Download, RefreshCw, Check, X as XIcon, MessageSquare, FileText, Loader2,
  } from "lucide-svelte";

  let { number }: { number: number } = $props();

  let repo = $derived(repoStore.activeRepo);
  let detail = $state<PrDetail | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(false);
  let text = $state("");
  let sending = $state<ReviewEvent | "comment" | null>(null);

  async function load() {
    const r = repo;
    if (!r) return;
    loading = true;
    try {
      const d = await withNetwork("forge", r.repoPath, (call) => forgePullRequestDetail(r.repoPath, number, call));
      if (d === CANCELLED) return;
      detail = d;
      error = null;
      if (d.pr.head_sha) r.ci = { ...r.ci, [d.pr.head_sha]: d.ci };
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loading = false;
    }
  }

  // Reload only when the pull request changes: what load() reads (network
  // state, the repository) must not re-run this.
  $effect(() => {
    void number;
    untrack(() => {
      detail = null;
      text = "";
      load();
    });
  });

  async function send(kind: ReviewEvent | "comment") {
    const r = repo;
    if (!r || sending) return;
    sending = kind;
    try {
      const done =
        kind === "comment"
          ? await withNetwork("forge", r.repoPath, (call) => forgeAddComment(r.repoPath, number, text, call))
          : await withNetwork("forge", r.repoPath, (call) => forgeSubmitReview(r.repoPath, number, kind, text, call));
      if (done === CANCELLED) return;
      toastStore.success(kind === "comment" ? i18n.t.commentAdded : i18n.t.reviewSubmitted);
      text = "";
      await load();
    } catch (e) {
      toastStore.error(errorMessage(e));
    } finally {
      sending = null;
    }
  }

  const stateLabel = (s: PrDetail["state"]) =>
    s === "merged" ? i18n.t.prStateMerged : s === "closed" ? i18n.t.prStateClosed : i18n.t.prStateOpen;
  const reviewLabel = (s: string) =>
    s === "approved" ? i18n.t.reviewApproved : s === "changes_requested" ? i18n.t.reviewChangesRequested : i18n.t.reviewCommented;
  /** ISO date → unix seconds for relativeTime. */
  const ts = (iso: string) => Math.floor(new Date(iso).getTime() / 1000) || 0;
  const section = "border-b border-border p-3";
  const heading = "mb-2 text-[11px] font-semibold uppercase tracking-wider text-text-muted";
</script>

<div data-pr-view={number} class="text-xs">
  {#if !detail}
    <div class="flex items-center gap-2 p-3 text-text-muted">
      {#if error}
        <span class="text-diff-remove">{error}</span>
        <button onclick={load} class="text-accent hover:underline">{i18n.t.refresh}</button>
      {:else}
        <Loader2 size={12} class="animate-spin" /> {i18n.t.prLoading}
      {/if}
    </div>
  {:else}
    {@const pr = detail.pr}
    <div class={section}>
      <div class="mb-1 flex items-start gap-2">
        <GitPullRequest size={14} class="mt-0.5 shrink-0 {detail.state === 'merged' ? 'text-purple-400' : detail.state === 'closed' ? 'text-diff-remove' : 'text-diff-add'}" />
        <h2 class="min-w-0 flex-1 text-sm font-medium text-text-primary">
          {pr.title} <span class="font-normal text-text-muted">#{pr.number}</span>
        </h2>
        <button onclick={load} disabled={loading} title={i18n.t.refresh} aria-label={i18n.t.refresh} class="rounded p-0.5 text-text-muted hover:text-text-primary disabled:opacity-40">
          <RefreshCw size={12} class={loading ? "animate-spin" : ""} />
        </button>
      </div>
      <div class="mb-2 flex flex-wrap items-center gap-x-2 gap-y-1 text-text-secondary">
        <span data-pr-state={detail.state} class="rounded bg-bg-tertiary px-1.5 py-0.5 font-medium">{stateLabel(detail.state)}</span>
        {#if pr.draft}<span class="rounded bg-bg-tertiary px-1.5 py-0.5">{i18n.t.draft}</span>{/if}
        <span>{pr.author}</span>
        <span class="font-mono text-text-muted">{pr.head_ref} → {pr.base_ref}</span>
      </div>
      <div class="flex gap-2">
        <button onclick={() => checkoutPullRequestAction(pr)} class="inline-flex items-center gap-1 rounded border border-border px-2 py-1 text-text-primary hover:bg-bg-hover">
          <Download size={12} /> {i18n.t.checkoutPr}
        </button>
        <button onclick={() => open(pr.html_url)} class="inline-flex items-center gap-1 rounded border border-border px-2 py-1 text-text-primary hover:bg-bg-hover">
          <ExternalLink size={12} /> {i18n.t.openInBrowser}
        </button>
      </div>
    </div>

    <div class={section}>
      <p class="whitespace-pre-wrap break-words text-text-primary">{detail.body || i18n.t.prNoDescription}</p>
    </div>

    {#if detail.ci.checks.length > 0}
      <div class={section} data-pr-checks>
        <div class="{heading} flex items-center gap-1.5">
          <CiBadge status={detail.ci} />
          {i18n.t.checks} · {i18n.t.ciSummary(detail.ci.checks.filter((c) => c.state === "success").length, detail.ci.checks.length)}
        </div>
        {#each detail.ci.checks as c}
          <div class="flex items-center gap-2 py-0.5">
            <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-current {ciColor(c.state)}"></span>
            {#if c.url}
              <button onclick={() => c.url && open(c.url)} class="min-w-0 truncate text-left text-text-primary hover:text-accent hover:underline">{c.name}</button>
            {:else}
              <span class="min-w-0 truncate text-text-primary">{c.name}</span>
            {/if}
            <span class="min-w-0 flex-1 truncate text-text-muted">{c.description}</span>
          </div>
        {/each}
      </div>
    {/if}

    <div class={section} data-pr-files>
      <div class={heading}>{i18n.t.prFilesChanged(detail.files.length)}</div>
      {#each detail.files as f}
        <div class="flex items-center gap-2 py-0.5">
          <FileText size={11} class="shrink-0 text-text-muted" />
          <span class="min-w-0 flex-1 truncate font-mono text-text-primary" title={`${f.status} ${f.path}`}>{f.path}</span>
          <span class="shrink-0 text-diff-add">+{f.additions}</span>
          <span class="shrink-0 text-diff-remove">−{f.deletions}</span>
        </div>
      {/each}
    </div>

    {#if detail.reviews.length > 0}
      <div class={section} data-pr-reviews>
        <div class={heading}>{i18n.t.prReviews}</div>
        {#each detail.reviews as r}
          <div class="py-0.5">
            <span class="font-medium text-text-primary">{r.author}</span>
            <span class={r.state === "approved" ? "text-diff-add" : r.state === "changes_requested" ? "text-diff-remove" : "text-text-secondary"}>
              {reviewLabel(r.state)}
            </span>
            {#if r.body}<p class="ml-2 whitespace-pre-wrap text-text-secondary">{r.body}</p>{/if}
          </div>
        {/each}
      </div>
    {/if}

    <div class={section} data-pr-comments>
      <div class={heading}>{i18n.t.prComments}</div>
      {#each detail.comments as c}
        <div class="mb-2">
          <div class="text-text-muted">
            <span class="font-medium text-text-primary">{c.author}</span>
            {#if c.created_at}· {relativeTime(ts(c.created_at), i18n.t)}{/if}
            {#if c.path}· <span class="font-mono">{c.path}{c.line ? `:${c.line}` : ""}</span>{/if}
          </div>
          <p class="whitespace-pre-wrap break-words text-text-primary">{c.body}</p>
        </div>
      {:else}
        <p class="text-text-muted">{i18n.t.prNoComments}</p>
      {/each}
    </div>

    {#if detail.state === "open"}
      <div class="p-3">
        <textarea
          bind:value={text}
          placeholder={i18n.t.reviewPlaceholder}
          aria-label={i18n.t.reviewPlaceholder}
          rows={3}
          class="w-full resize-none rounded border border-border bg-bg-primary px-2 py-1.5 text-xs text-text-primary placeholder:text-text-muted focus:border-accent focus:outline-none"
        ></textarea>
        <div class="mt-2 flex flex-wrap justify-end gap-1.5">
          <button
            onclick={() => send("comment")}
            disabled={!text.trim() || !!sending}
            class="inline-flex items-center gap-1 rounded border border-border px-2 py-1 text-text-primary hover:bg-bg-hover disabled:opacity-40"
          >
            <MessageSquare size={12} /> {i18n.t.commentAction}
          </button>
          <button
            onclick={() => send("request_changes")}
            disabled={!!sending}
            class="inline-flex items-center gap-1 rounded bg-diff-remove/20 px-2 py-1 font-medium text-diff-remove hover:bg-diff-remove/30 disabled:opacity-40"
          >
            <XIcon size={12} /> {i18n.t.requestChanges}
          </button>
          <button
            onclick={() => send("approve")}
            disabled={!!sending}
            class="inline-flex items-center gap-1 rounded bg-diff-add/20 px-2 py-1 font-medium text-diff-add hover:bg-diff-add/30 disabled:opacity-40"
          >
            <Check size={12} /> {i18n.t.approve}
          </button>
        </div>
      </div>
    {/if}
  {/if}
</div>
