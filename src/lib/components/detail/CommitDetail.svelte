<script lang="ts">
  import type { CommitNode, SignatureInfo } from "$lib/types";
  import { relativeTime } from "$lib/utils/time";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { verifyCommit } from "$lib/services/git";
  import { loadCi } from "$lib/services/repo-actions";
  import { ciColor } from "$lib/utils/forge";
  import { open } from "@tauri-apps/plugin-shell";
  import CiBadge from "../CiBadge.svelte";
  import { GitCommit, User, Clock, ShieldCheck, ShieldAlert, ShieldQuestion, Loader2 } from "lucide-svelte";

  let { commit }: { commit: CommitNode } = $props();

  let signature = $state<SignatureInfo | null>(null);
  let checking = $state(false);

  $effect(() => {
    const oid = commit.oid;
    const repoPath = repoStore.activeRepo?.repoPath;
    signature = null;
    if (!commit.signed || !repoPath) return;
    let stale = false;
    checking = true;
    verifyCommit(repoPath, oid)
      .then((s) => !stale && (signature = s))
      .catch(() => {})
      .finally(() => !stale && (checking = false));
    return () => {
      stale = true;
    };
  });

  let ci = $derived(repoStore.activeRepo?.ci[commit.oid] ?? null);

  // Ask the forge about this commit once, if nobody has yet.
  $effect(() => {
    const repo = repoStore.activeRepo;
    const oid = commit.oid;
    if (repo?.forge && !repo.forgeNeedsAuth && !(oid in repo.ci)) loadCi(repo, [oid]);
  });

  const good = (s: string) => s === "G" || s === "U";
  const bad = (s: string) => s === "B" || s === "R";
  let label = $derived(
    signature ? (i18n.t[`sig${signature.status}` as keyof typeof i18n.t] as string | undefined) ?? signature.status : "",
  );
</script>

<div class="border-b border-border p-3">
  <div class="mb-2 flex items-center gap-2">
    <GitCommit size={14} class="text-accent" />
    <span class="font-mono text-xs text-accent">{commit.oid}</span>
  </div>

  <p class="mb-3 text-sm font-medium text-text-primary">{commit.message}</p>

  {#if commit.body}
    <p class="mb-3 whitespace-pre-wrap break-words text-xs text-text-secondary">{commit.body}</p>
  {/if}

  <div class="space-y-1 text-xs text-text-secondary">
    <div class="flex items-center gap-2">
      <User size={12} />
      <span>{commit.author_name} &lt;{commit.author_email}&gt;</span>
    </div>
    <div class="flex items-center gap-2">
      <Clock size={12} />
      <span>{relativeTime(commit.author_timestamp, i18n.t)}</span>
    </div>
  </div>

  {#if commit.signed}
    <div data-signature={signature?.status ?? ""} class="mt-2 text-xs">
      {#if checking && !signature}
        <div class="flex items-center gap-2 text-text-muted">
          <Loader2 size={12} class="animate-spin" />
          {i18n.t.sigChecking}
        </div>
      {:else if signature}
        <div
          class="flex items-center gap-2"
          class:text-diff-add={good(signature.status)}
          class:text-diff-remove={bad(signature.status)}
          class:text-yellow-400={!good(signature.status) && !bad(signature.status)}
        >
          {#if good(signature.status)}
            <ShieldCheck size={12} />
          {:else if bad(signature.status)}
            <ShieldAlert size={12} />
          {:else}
            <ShieldQuestion size={12} />
          {/if}
          <span class="font-medium">{label}</span>
        </div>
        {#if signature.signer}
          <div class="ml-5 text-text-secondary">{i18n.t.sigSigner}: {signature.signer}</div>
        {/if}
        {#if signature.fingerprint || signature.key}
          <div class="ml-5 truncate font-mono text-[10px] text-text-muted" title={signature.fingerprint || signature.key}>
            {i18n.t.sigKey}: {signature.fingerprint || signature.key}
          </div>
        {/if}
        {#if signature.status === "E"}
          <p class="ml-5 mt-1 text-text-muted">{i18n.t.sigEHint}</p>
        {/if}
      {/if}
    </div>
  {/if}

  {#if ci && ci.checks.length > 0}
    <div data-commit-checks class="mt-2 text-xs">
      <div class="flex items-center gap-1.5 text-text-secondary">
        <CiBadge status={ci} />
        {i18n.t.checks} · {i18n.t.ciSummary(ci.checks.filter((c) => c.state === "success").length, ci.checks.length)}
      </div>
      {#each ci.checks as c}
        <div class="ml-5 flex items-center gap-1.5">
          <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-current {ciColor(c.state)}"></span>
          {#if c.url}
            <button onclick={() => c.url && open(c.url)} class="min-w-0 truncate text-left text-text-primary hover:text-accent hover:underline">{c.name}</button>
          {:else}
            <span class="min-w-0 truncate text-text-primary">{c.name}</span>
          {/if}
        </div>
      {/each}
    </div>
  {/if}

  {#if commit.parents.length > 0}
    <div class="mt-2 text-xs text-text-muted">
      {i18n.t.parents}: {commit.parents.map((p) => p.slice(0, 7)).join(", ")}
    </div>
  {/if}
</div>
