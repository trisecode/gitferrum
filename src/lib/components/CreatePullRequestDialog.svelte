<script lang="ts">
  import { untrack } from "svelte";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { checkPushStatus, forgeCreatePullRequest, forgeDefaultBranch } from "$lib/services/git";
  import { withNetwork, CANCELLED, errorMessage } from "$lib/services/network";
  import { loadPullRequests, pushAction } from "$lib/services/repo-actions";
  import { GitPullRequestCreate, X, AlertTriangle, Sparkles, Square, Loader2 } from "lucide-svelte";
  import { generatePullRequest, splitPullRequest, aiErrorMessage, isCancelled } from "$lib/services/ai";
  import { aiStore } from "$lib/stores/ai.svelte";
  import { forgeName } from "$lib/utils/forge";

  let repo = $derived(repoStore.activeRepo);
  let head = $derived(repo?.currentBranch ?? "");
  let remote = $derived(repo?.forge?.remote ?? "origin");
  /** Branches the service knows, from the remote's tracking refs. */
  let bases = $derived(
    (repo?.branches ?? [])
      .filter((b) => b.kind === "remotebranch" && b.name.startsWith(`${remote}/`))
      .map((b) => b.name.slice(remote.length + 1))
      .filter((b) => b !== "HEAD" && b !== head),
  );
  let headCommit = $derived(repo?.commitGraph?.nodes.find((n) => n.refs.some((r) => r.is_head)) ?? null);

  let base = $state("");
  let title = $state(repoStore.activeRepo?.commitGraph?.nodes.find((n) => n.refs.some((r) => r.is_head))?.message ?? "");
  let body = $state("");
  let draft = $state(false);
  let needsPush = $state(false);
  let creating = $state(false);

  /** The user chose the base: the service's default no longer replaces it. */
  let basePicked = $state(false);

  // A base right away from the known branches (the select shows its first
  // option anyway); the service's default branch replaces it when it answers.
  $effect(() => {
    if (!base && bases.length > 0) base = ["main", "master", "develop"].find((b) => bases.includes(b)) ?? bases[0];
  });

  $effect(() => {
    const r = repo;
    if (!r) return;
    // Only `repo` re-runs this: the network activity it records is state
    // too, and reading it here looped.
    untrack(() => {
      checkPushStatus(r.repoPath)
        .then((s) => (needsPush = !s.has_upstream || (r.status?.ahead ?? 0) > 0))
        .catch(() => (needsPush = true));
      withNetwork("forge", r.repoPath, (call) => forgeDefaultBranch(r.repoPath, call))
        .then((b) => {
          if (b !== CANCELLED && b && !basePicked) base = b;
        })
        .catch(() => {});
    });
  });

  /** The assistant's request id while it writes the title and description. */
  let aiRequest = $state<string | null>(null);
  let generating = $state(false);

  async function generate() {
    const r = repo;
    if (!r || generating || !base) return;
    // A description typed first guides the assistant.
    const hint = body.trim() || null;
    const before = { title, body };
    generating = true;
    let streamed = "";
    try {
      const pr = await generatePullRequest(
        r.repoPath,
        remote,
        base,
        hint,
        (t) => {
          streamed += t;
          const live = splitPullRequest(streamed);
          title = live.title;
          body = live.body;
        },
        (id) => (aiRequest = id),
      );
      title = pr.title || before.title;
      body = pr.body;
    } catch (e) {
      title = before.title;
      body = before.body;
      if (!isCancelled(e)) toastStore.error(aiErrorMessage(e));
    } finally {
      generating = false;
      aiRequest = null;
    }
  }

  function close() {
    if (aiRequest) aiStore.cancel(aiRequest);
    uiStore.createPullRequestOpen = false;
  }

  async function push() {
    await pushAction();
    const r = repo;
    if (!r) return;
    const s = await checkPushStatus(r.repoPath).catch(() => null);
    needsPush = !s?.has_upstream || (r.status?.ahead ?? 0) > 0;
  }

  async function create(e: SubmitEvent) {
    e.preventDefault();
    const r = repo;
    if (!r || creating || !title.trim() || !base || !head) return;
    creating = true;
    try {
      const pr = await withNetwork("forge", r.repoPath, (call) =>
        forgeCreatePullRequest(r.repoPath, { title: title.trim(), body, head, base, draft }, call),
      );
      if (pr === CANCELLED) return;
      toastStore.success(i18n.t.prCreated(pr.number));
      close();
      await loadPullRequests(r);
    } catch (err) {
      toastStore.error(errorMessage(err));
    } finally {
      creating = false;
    }
  }

  const field =
    "w-full rounded border border-border bg-bg-primary px-3 py-1.5 text-sm text-text-primary focus:border-accent focus:outline-none";
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" onkeydown={(e) => e.key === "Escape" && close()}>
  <form onsubmit={create} class="w-[560px] max-w-[95vw] rounded-lg border border-border bg-bg-secondary shadow-2xl">
    <div class="flex items-center gap-2 border-b border-border px-4 py-3">
      <GitPullRequestCreate size={16} class="text-accent" />
      <span class="text-sm font-semibold text-text-primary">{i18n.t.createPullRequest}</span>
      {#if repo?.forge}
        <span class="font-mono text-xs text-text-muted">{forgeName(repo.forge.kind)} · {repo.forge.owner}/{repo.forge.name}</span>
      {/if}
      <div class="flex-1"></div>
      <button type="button" onclick={close} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary">
        <X size={14} />
      </button>
    </div>

    <div class="space-y-3 p-4">
      <div class="grid grid-cols-2 gap-3">
        <div>
          <span class="mb-1 block text-xs font-medium text-text-secondary">{i18n.t.prHead}</span>
          <div class="truncate rounded border border-border bg-bg-tertiary px-3 py-1.5 font-mono text-sm text-text-primary">{head}</div>
        </div>
        <div>
          <label for="pr-base" class="mb-1 block text-xs font-medium text-text-secondary">{i18n.t.prBase}</label>
          <select id="pr-base" bind:value={base} onchange={() => (basePicked = true)} class="{field} font-mono">
            {#if base && !bases.includes(base)}<option value={base}>{base}</option>{/if}
            {#each bases as b}<option value={b}>{b}</option>{/each}
          </select>
        </div>
      </div>

      {#if needsPush}
        <div class="flex items-center gap-2 rounded border border-yellow-400/40 bg-yellow-400/10 px-3 py-2 text-xs text-yellow-300">
          <AlertTriangle size={14} class="shrink-0" />
          <span class="flex-1">{i18n.t.prNeedsPush(repo?.forge ? forgeName(repo.forge.kind) : "")}</span>
          <button type="button" onclick={push} class="rounded bg-accent px-2 py-0.5 font-medium text-white hover:bg-accent-hover">{i18n.t.push}</button>
        </div>
      {/if}

      <div>
        <label for="pr-title" class="mb-1 block text-xs font-medium text-text-secondary">{i18n.t.prTitle}</label>
        <input id="pr-title" bind:value={title} placeholder={headCommit?.message ?? ""} class={field} />
      </div>
      <div>
        <div class="mb-1 flex items-center gap-2">
          <label for="pr-body" class="text-xs font-medium text-text-secondary">{i18n.t.prBody}</label>
          <div class="flex-1"></div>
          {#if generating}
            <span class="flex items-center gap-1 text-[11px] text-text-muted"><Loader2 size={11} class="animate-spin" /> {i18n.t.aiPrWriting}</span>
            <button
              type="button"
              onclick={() => aiRequest && aiStore.cancel(aiRequest)}
              title={i18n.t.aiStop}
              aria-label={i18n.t.aiStop}
              class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
            ><Square size={11} /></button>
          {:else}
            <button
              type="button"
              data-ai-pr-generate
              onclick={generate}
              disabled={!base || creating}
              title={i18n.t.aiPrGenerateHint(aiStore.label())}
              class="flex items-center gap-1 rounded border border-accent/50 px-2 py-0.5 text-[11px] text-accent hover:bg-accent/10 disabled:opacity-40"
            ><Sparkles size={11} /> {i18n.t.aiPrGenerate}</button>
          {/if}
        </div>
        <textarea id="pr-body" bind:value={body} rows="10" readonly={generating} class="{field} resize-y"></textarea>
      </div>
      <label class="flex items-center gap-2 text-xs text-text-secondary">
        <input type="checkbox" bind:checked={draft} class="accent-accent" />
        {i18n.t.prDraft}
      </label>
    </div>

    <div class="flex items-center justify-end gap-2 border-t border-border px-4 py-2">
      <button type="button" onclick={close} class="rounded px-3 py-1.5 text-sm text-text-secondary hover:bg-bg-hover">{i18n.t.cancel}</button>
      <button
        type="submit"
        disabled={creating || generating || !title.trim() || !base || !head}
        class="rounded bg-accent px-3 py-1.5 text-sm font-medium text-white hover:bg-accent-hover disabled:opacity-50"
      >
        {i18n.t.createPullRequest}
      </button>
    </div>
  </form>
</div>
