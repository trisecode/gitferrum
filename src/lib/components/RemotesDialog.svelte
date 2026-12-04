<script lang="ts">
  import type { RemoteInfo } from "$lib/types";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { networkStore } from "$lib/stores/network.svelte";
  import { listRemotes, addRemote, removeRemote, renameRemote, setRemoteUrl } from "$lib/services/git";
  import { fetchAction, refreshRepo } from "$lib/services/repo-actions";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import NetworkActivity from "./NetworkActivity.svelte";
  import { X, Globe, Plus, Pencil, Trash2, RefreshCw } from "lucide-svelte";

  interface Draft {
    original: string | null;
    name: string;
    fetchUrl: string;
    pushUrl: string;
  }

  let remotes = $state<RemoteInfo[]>([]);
  let loading = $state(true);
  let draft = $state<Draft | null>(null);
  let saving = $state(false);
  let confirmRemove = $state<string | null>(null);

  let repo = $derived(repoStore.activeRepo);
  let busy = $derived(!!networkStore.forRepo(repo?.repoPath));

  async function load() {
    if (!repo) return;
    loading = true;
    try {
      remotes = await listRemotes(repo.repoPath);
    } catch (e) {
      toastStore.error(String(e));
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    repoStore.activeRepoId;
    load();
  });

  function close() {
    uiStore.remotesDialogOpen = false;
  }

  function edit(r: RemoteInfo) {
    draft = {
      original: r.name,
      name: r.name,
      fetchUrl: r.fetch_url,
      pushUrl: r.push_url === r.fetch_url ? "" : r.push_url,
    };
  }

  function startAdd() {
    draft = { original: null, name: remotes.length === 0 ? "origin" : "", fetchUrl: "", pushUrl: "" };
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!repo || !draft || saving) return;
    const d = draft;
    const name = d.name.trim();
    if (!name || !d.fetchUrl.trim()) return;
    saving = true;
    try {
      if (d.original === null) {
        await addRemote(repo.repoPath, name, d.fetchUrl);
        if (d.pushUrl.trim()) await setRemoteUrl(repo.repoPath, name, d.fetchUrl, d.pushUrl);
        toastStore.success(i18n.t.remoteAdded(name));
      } else {
        if (name !== d.original) await renameRemote(repo.repoPath, d.original, name);
        await setRemoteUrl(repo.repoPath, name, d.fetchUrl, d.pushUrl.trim() || null);
        toastStore.success(i18n.t.remoteUpdated(name));
      }
      draft = null;
      await load();
      await refreshRepo();
    } catch (err) {
      toastStore.error(String(err));
    } finally {
      saving = false;
    }
  }

  async function remove() {
    const name = confirmRemove;
    confirmRemove = null;
    if (!repo || !name) return;
    try {
      await removeRemote(repo.repoPath, name);
      toastStore.success(i18n.t.remoteRemoved(name));
      await load();
      await refreshRepo();
    } catch (e) {
      toastStore.error(String(e));
    }
  }

  const input =
    "w-full rounded border border-border bg-bg-primary px-2 py-1 text-xs text-text-primary placeholder:text-text-muted focus:border-accent focus:outline-none";
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/50"
  onkeydown={(e) => e.key === "Escape" && !confirmRemove && close()}
>
  <div class="flex max-h-[80vh] w-[640px] max-w-[95vw] flex-col rounded-lg border border-border bg-bg-secondary shadow-2xl">
    <div class="flex items-center gap-2 border-b border-border px-4 py-3">
      <Globe size={16} class="text-accent" />
      <span class="text-sm font-semibold text-text-primary">{i18n.t.manageRemotes}</span>
      <div class="flex-1"></div>
      <button onclick={close} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary">
        <X size={14} />
      </button>
    </div>

    <NetworkActivity />

    <div class="flex-1 space-y-2 overflow-y-auto p-4">
      {#if loading}
        <div class="py-4 text-center text-xs text-text-muted">{i18n.t.loading}</div>
      {:else}
        {#each remotes as r (r.name)}
          {#if draft?.original === r.name}
            {@render form()}
          {:else}
            <div class="flex items-start gap-3 rounded border border-border bg-bg-primary px-3 py-2">
              <div class="min-w-0 flex-1">
                <div class="text-sm font-medium text-text-primary">{r.name}</div>
                <div class="truncate font-mono text-[11px] text-text-secondary" title={r.fetch_url}>{r.fetch_url}</div>
                {#if r.push_url !== r.fetch_url}
                  <div class="truncate font-mono text-[11px] text-text-muted" title={r.push_url}>
                    {i18n.t.pushUrl}: {r.push_url}
                  </div>
                {/if}
              </div>
              <div class="flex shrink-0 items-center gap-0.5">
                <button
                  onclick={() => fetchAction(repo, { remote: r.name })}
                  disabled={busy}
                  title={i18n.t.fetchRemote}
                  class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary disabled:opacity-40"
                >
                  <RefreshCw size={13} />
                </button>
                <button onclick={() => edit(r)} title={i18n.t.editRemote} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary">
                  <Pencil size={13} />
                </button>
                <button onclick={() => (confirmRemove = r.name)} title={i18n.t.removeRemote} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-diff-remove">
                  <Trash2 size={13} />
                </button>
              </div>
            </div>
          {/if}
        {:else}
          {#if !draft}
            <div class="py-4 text-center text-xs text-text-muted">{i18n.t.noRemotesConfigured}</div>
          {/if}
        {/each}

        {#if draft && draft.original === null}
          {@render form()}
        {/if}
      {/if}
    </div>

    <div class="flex items-center justify-between border-t border-border px-4 py-2">
      <button
        onclick={startAdd}
        disabled={!!draft}
        class="flex items-center gap-1 rounded px-2 py-1 text-xs text-text-secondary hover:bg-bg-hover hover:text-text-primary disabled:opacity-40"
      >
        <Plus size={13} /> {i18n.t.addRemote}
      </button>
      <button onclick={close} class="rounded px-3 py-1.5 text-xs text-text-secondary hover:bg-bg-hover">{i18n.t.close}</button>
    </div>
  </div>
</div>

{#snippet form()}
  {#if draft}
    <form onsubmit={save} class="space-y-2 rounded border border-accent/50 bg-bg-primary p-3">
      <div class="grid grid-cols-[90px_1fr] items-center gap-2">
        <label for="remote-name" class="text-xs text-text-secondary">{i18n.t.remoteName}</label>
        <!-- svelte-ignore a11y_autofocus -->
        <input id="remote-name" bind:value={draft.name} class={input} autofocus />
        <label for="remote-fetch" class="text-xs text-text-secondary">{i18n.t.fetchUrl}</label>
        <input id="remote-fetch" bind:value={draft.fetchUrl} placeholder={i18n.t.urlPlaceholder} class="{input} font-mono" />
        <label for="remote-push" class="text-xs text-text-secondary">{i18n.t.pushUrl}</label>
        <input id="remote-push" bind:value={draft.pushUrl} placeholder={i18n.t.pushUrlHint} class="{input} font-mono" />
      </div>
      <div class="flex justify-end gap-1">
        <button type="button" onclick={() => (draft = null)} class="rounded px-2 py-1 text-xs text-text-secondary hover:bg-bg-hover">{i18n.t.cancel}</button>
        <button
          type="submit"
          disabled={saving || !draft.name.trim() || !draft.fetchUrl.trim()}
          class="rounded bg-accent px-2 py-1 text-xs font-medium text-white hover:bg-accent-hover disabled:opacity-50"
        >
          {draft.original === null ? i18n.t.addRemote : i18n.t.save}
        </button>
      </div>
    </form>
  {/if}
{/snippet}

{#if confirmRemove}
  <ConfirmDialog
    title={i18n.t.removeRemoteTitle}
    message={i18n.t.removeRemoteMessage(confirmRemove)}
    confirmLabel={i18n.t.removeRemote}
    onconfirm={remove}
    oncancel={() => (confirmRemove = null)}
  />
{/if}
