<script lang="ts">
  import { onMount } from "svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { getGitConfig, sshKeyGenerate, sshKeys, sshKeyTest, sshKeyUpload } from "$lib/services/git";
  import { CANCELLED, errorMessage, withNetwork } from "$lib/services/network";
  import { freeKeyName, sshErrorCode, sshHosts } from "$lib/utils/sshkeys";
  import type { SshKey, SshTest } from "$lib/types";
  import { Copy, KeyRound, Plus, RefreshCw, Upload, PlugZap, Check, X } from "lucide-svelte";
  import SettingsCard from "./SettingsCard.svelte";
  import SettingRow from "./SettingRow.svelte";
  import { input, primaryButton, secondaryButton, segment } from "./styles";

  let keys = $state<SshKey[]>([]);
  let loading = $state(true);

  // New key form.
  let creating = $state(false);
  let kind = $state<"ed25519" | "rsa">("ed25519");
  let name = $state("");
  let comment = $state("");
  let passphrase = $state("");
  let busy = $state(false);
  let formError = $state("");

  // The key being added to a service.
  let connecting = $state<string | null>(null);
  let hosts = $derived(sshHosts([...repoStore.repos.values()].flatMap((r) => (r.forge && r.forge.kind !== "azure" ? [r.forge.host] : []))));
  let host = $state("github.com");
  let title = $state("");
  let uploading = $state(false);
  let testing = $state(false);
  let test = $state<SshTest | null>(null);
  let connectError = $state("");

  async function reload() {
    try {
      keys = await sshKeys();
    } catch (e) {
      toastStore.error(errorMessage(e));
    } finally {
      loading = false;
    }
  }

  onMount(async () => {
    await reload();
    try {
      comment = (await getGitConfig()).email;
    } catch {
      // No global email: the comment stays empty.
    }
  });

  function openForm() {
    creating = true;
    formError = "";
    passphrase = "";
    name = freeKeyName(keys, kind);
  }

  function pickKind(k: "ed25519" | "rsa") {
    // Follow the type while the name is still the suggested one.
    if (name === freeKeyName(keys, kind)) name = freeKeyName(keys, k);
    kind = k;
  }

  function messageFor(e: unknown): string {
    const t = i18n.t;
    switch (sshErrorCode(e)) {
      case "bad-name":
        return t.sshBadName;
      case "exists":
        return t.sshExists;
      case "keygen-missing":
        return t.sshKeygenMissing;
      case "missing":
        return t.sshMissing;
      case "in-use":
        return t.sshInUse;
      case "scope":
        return t.sshScope(host);
      case "unknown-host":
        return t.sshUnknownHost;
      default:
        return errorMessage(e);
    }
  }

  async function create(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    formError = "";
    try {
      const key = await sshKeyGenerate({ name: name.trim(), kind, comment, passphrase });
      passphrase = "";
      creating = false;
      await reload();
      toastStore.success(i18n.t.sshCreated(key.name));
      openConnect(key);
    } catch (err) {
      formError = messageFor(err);
    } finally {
      busy = false;
    }
  }

  async function copy(key: SshKey) {
    await navigator.clipboard.writeText(key.public_key);
    toastStore.success(i18n.t.sshCopied);
  }

  function openConnect(key: SshKey) {
    if (connecting === key.name) {
      connecting = null;
      return;
    }
    connecting = key.name;
    if (!hosts.includes(host)) host = hosts[0];
    title = key.comment ? `GitFerrum (${key.comment})` : `GitFerrum (${key.name})`;
    test = null;
    connectError = "";
  }

  async function upload(key: SshKey) {
    uploading = true;
    connectError = "";
    try {
      const done = await withNetwork("forge", "", (call) => sshKeyUpload(host, title.trim() || key.name, key.public_key, call));
      if (done !== CANCELLED) toastStore.success(i18n.t.sshAdded(host));
    } catch (e) {
      connectError = messageFor(e);
    } finally {
      uploading = false;
    }
  }

  async function tryKey(key: SshKey) {
    testing = true;
    test = null;
    connectError = "";
    try {
      test = await sshKeyTest(host, key.path);
    } catch (e) {
      connectError = messageFor(e);
    } finally {
      testing = false;
    }
  }
</script>

<div class="space-y-4">
  <SettingsCard title={i18n.t.sshKeys} description="~/.ssh">
    {#snippet actions()}
      <button onclick={openForm} disabled={creating} data-ssh-new class={primaryButton}>
        <Plus size={12} />
        {i18n.t.sshNewKey}
      </button>
    {/snippet}

    {#if creating}
      <form onsubmit={create} data-ssh-form class="bg-bg-primary/60">
        <SettingRow label={i18n.t.sshKeyType} hint={i18n.t.sshKeyTypeHint}>
          <div class="grid grid-cols-2 gap-1.5">
            <button type="button" onclick={() => pickKind("ed25519")} data-ssh-kind="ed25519" class={segment(kind === "ed25519")}>Ed25519</button>
            <button type="button" onclick={() => pickKind("rsa")} data-ssh-kind="rsa" class={segment(kind === "rsa")}>RSA 4096</button>
          </div>
        </SettingRow>
        <SettingRow label={i18n.t.sshKeyName} for="ssh-name">
          <input id="ssh-name" bind:value={name} data-ssh-name spellcheck="false" autocomplete="off" class="{input} font-mono" />
        </SettingRow>
        <SettingRow label={i18n.t.sshKeyComment} hint={i18n.t.sshKeyCommentHint} for="ssh-comment">
          <input id="ssh-comment" bind:value={comment} data-ssh-comment spellcheck="false" class={input} />
        </SettingRow>
        <SettingRow label={i18n.t.sshPassphrase} hint={i18n.t.sshPassphraseHint} for="ssh-passphrase">
          <input id="ssh-passphrase" type="password" bind:value={passphrase} data-ssh-passphrase autocomplete="new-password" class={input} />
        </SettingRow>
        <div class="flex items-center gap-2 px-4 py-2.5">
          {#if formError}
            <p data-ssh-error class="min-w-0 flex-1 text-[11px] text-diff-remove">{formError}</p>
          {:else}
            <div class="flex-1"></div>
          {/if}
          <button type="button" onclick={() => (creating = false)} class={secondaryButton}>{i18n.t.cancel}</button>
          <button type="submit" disabled={busy || !name.trim()} data-ssh-create class={primaryButton}>
            {#if busy}<RefreshCw size={12} class="animate-spin" />{/if}
            {i18n.t.sshCreate}
          </button>
        </div>
      </form>
    {/if}

    {#if loading}
      <p class="px-4 py-6 text-center text-xs text-text-muted">…</p>
    {:else if keys.length === 0}
      <p data-ssh-empty class="px-4 py-6 text-center text-xs text-text-muted">{i18n.t.sshNoKeys}</p>
    {:else}
      {#each keys as key (key.name)}
        <div data-ssh-key={key.name} class="px-4 py-2.5">
          <div class="flex items-start gap-3">
            <KeyRound size={14} class="mt-0.5 shrink-0 text-text-muted" />
            <div class="min-w-0 flex-1">
              <div class="flex items-baseline gap-2">
                <span class="font-mono text-xs font-medium text-text-primary">{key.name}</span>
                <span data-ssh-type class="text-[10px] uppercase text-text-muted">{key.kind}{key.bits ? ` ${key.bits}` : ""}</span>
                {#if !key.has_private}
                  <span class="text-[10px] text-yellow-500">{i18n.t.sshPublicOnly}</span>
                {/if}
              </div>
              <div data-ssh-fingerprint class="truncate font-mono text-[10px] text-text-muted" title={key.fingerprint}>{key.fingerprint}</div>
              {#if key.comment}<div data-ssh-comment-text class="truncate text-[11px] text-text-secondary">{key.comment}</div>{/if}
            </div>
            <button onclick={() => copy(key)} title={i18n.t.sshCopyPublic} aria-label={i18n.t.sshCopyPublic} data-ssh-copy class={secondaryButton}>
              <Copy size={12} />
            </button>
            <button onclick={() => openConnect(key)} disabled={!key.has_private} data-ssh-connect class={secondaryButton} aria-expanded={connecting === key.name}>
              <Upload size={12} />
              {i18n.t.sshAddToAccount}
            </button>
          </div>

          {#if connecting === key.name}
            <div data-ssh-connect-panel class="ml-6 mt-2.5 space-y-2 rounded-md border border-border bg-bg-primary/60 p-3">
              <div class="grid grid-cols-[1fr_1.4fr] gap-2">
                <label class="text-[11px] text-text-secondary">
                  {i18n.t.sshService}
                  <select bind:value={host} onchange={() => (test = null)} data-ssh-host class="{input} mt-1">
                    {#each hosts as h}<option value={h}>{h}</option>{/each}
                  </select>
                </label>
                <label class="text-[11px] text-text-secondary">
                  {i18n.t.sshKeyTitle}
                  <input bind:value={title} data-ssh-title class="{input} mt-1" />
                </label>
              </div>
              <div class="flex items-center gap-2">
                <button onclick={() => upload(key)} disabled={uploading} data-ssh-upload class={primaryButton}>
                  {#if uploading}<RefreshCw size={12} class="animate-spin" />{:else}<Upload size={12} />{/if}
                  {i18n.t.sshAdd}
                </button>
                <button onclick={() => tryKey(key)} disabled={testing} data-ssh-test class={secondaryButton}>
                  {#if testing}<RefreshCw size={12} class="animate-spin" />{:else}<PlugZap size={12} />{/if}
                  {testing ? i18n.t.sshTesting : i18n.t.sshTest}
                </button>
              </div>
              {#if connectError}
                <p data-ssh-connect-error class="text-[11px] text-diff-remove">{connectError}</p>
              {/if}
              {#if test}
                <div data-ssh-test-result class="flex items-start gap-1.5 text-[11px] {test.ok ? 'text-diff-add' : 'text-diff-remove'}">
                  {#if test.ok}<Check size={12} class="mt-0.5 shrink-0" />{:else}<X size={12} class="mt-0.5 shrink-0" />{/if}
                  <div class="min-w-0">
                    <div>{test.ok ? i18n.t.sshTestOk(test.user) : i18n.t.sshTestFailed}</div>
                    {#if !test.ok && test.output}
                      <pre class="mt-1 max-h-20 overflow-y-auto whitespace-pre-wrap break-all font-mono text-[10px] text-text-muted">{test.output}</pre>
                    {/if}
                  </div>
                </div>
              {/if}
            </div>
          {/if}
        </div>
      {/each}
    {/if}
  </SettingsCard>
</div>
