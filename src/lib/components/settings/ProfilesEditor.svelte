<script lang="ts">
  import { identityStore } from "$lib/stores/identity.svelte";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { newProfile, profileProblem } from "$lib/utils/profiles";
  import type { SavedProfile, SigningFormat } from "$lib/types";
  import { Plus, Trash2, Lock, Check, FolderGit2, Globe } from "lucide-svelte";

  /** Working copy: saved on every valid change. */
  let profiles = $state<SavedProfile[]>(structuredClone($state.snapshot(identityStore.profiles)));
  let selectedId = $state<string | null>(identityStore.current?.id ?? identityStore.profiles[0]?.id ?? null);
  let selected = $derived(profiles.find((p) => p.id === selectedId) ?? null);
  let patternsText = $state("");
  let busy = $state(false);

  $effect(() => {
    // Reload the pattern text when switching profiles only.
    const id = selectedId;
    const p = profiles.find((x) => x.id === id);
    patternsText = p ? p.remotePatterns.join("\n") : "";
  });

  const formats: { value: SigningFormat; label: string }[] = [
    { value: "openpgp", label: "GPG" },
    { value: "ssh", label: "SSH" },
    { value: "x509", label: "X.509" },
  ];

  const input =
    "w-full rounded border border-border bg-bg-primary px-2.5 py-1.5 text-xs text-text-primary placeholder:text-text-muted focus:border-accent focus:outline-none";

  function persist() {
    identityStore.saveProfiles($state.snapshot(profiles) as SavedProfile[]);
  }

  function add() {
    const p = newProfile(identityStore.identity);
    profiles.push(p);
    selectedId = p.id;
    persist();
  }

  function remove(id: string) {
    profiles = profiles.filter((p) => p.id !== id);
    selectedId = profiles[0]?.id ?? null;
    persist();
  }

  function setPatterns(text: string) {
    patternsText = text;
    if (selected) {
      selected.remotePatterns = text.split("\n").map((l) => l.trim()).filter(Boolean);
      persist();
    }
  }

  let problem = $derived(selected ? profileProblem(selected) : null);
  let problemText = $derived(
    problem === "name"
      ? i18n.t.profileNeedsName
      : problem === "email"
        ? i18n.t.profileNeedsEmail
        : problem === "key"
          ? i18n.t.profileNeedsKey
          : "",
  );
  let keyHint = $derived(
    selected?.signingFormat === "ssh"
      ? i18n.t.signingKeyHintSsh
      : selected?.signingFormat === "x509"
        ? i18n.t.signingKeyHintX509
        : i18n.t.signingKeyHintOpenpgp,
  );

  async function apply(scope: "repo" | "global") {
    if (!selected || problem) return;
    busy = true;
    try {
      persist();
      await identityStore.apply(selected, scope);
      toastStore.success(i18n.t.profileApplied(selected.label || selected.name));
    } catch (e) {
      toastStore.error(String(e));
    } finally {
      busy = false;
    }
  }
</script>

<div class="space-y-3">
  <p class="text-xs text-text-secondary">{i18n.t.profilesHint}</p>

  <div class="flex gap-3">
    <!-- List -->
    <div class="w-40 shrink-0 space-y-1">
      {#each profiles as p (p.id)}
        <button
          data-profile={p.label || p.name}
          onclick={() => (selectedId = p.id)}
          class="flex w-full items-center gap-1.5 rounded px-2 py-1.5 text-left text-xs transition-colors"
          class:bg-accent={selectedId === p.id}
          class:text-white={selectedId === p.id}
          class:text-text-primary={selectedId !== p.id}
          class:hover:bg-bg-hover={selectedId !== p.id}
        >
          <span class="min-w-0 flex-1 truncate">{p.label || p.name || i18n.t.newProfile}</span>
          {#if identityStore.current?.id === p.id}<Check size={11} />{/if}
          {#if p.sign}<Lock size={10} />{/if}
        </button>
      {/each}
      <button
        onclick={add}
        class="flex w-full items-center gap-1.5 rounded border border-dashed border-border px-2 py-1.5 text-xs text-text-secondary hover:bg-bg-hover hover:text-text-primary"
      >
        <Plus size={12} />
        {i18n.t.newProfile}
      </button>
    </div>

    <!-- Editor -->
    {#if selected}
      <div class="min-w-0 flex-1 space-y-2.5">
        <div>
          <label for="profile-label" class="mb-1 block text-xs text-text-secondary">{i18n.t.profileLabel}</label>
          <input id="profile-label" class={input} bind:value={selected.label} oninput={persist} placeholder={i18n.t.profileLabelPlaceholder} />
        </div>
        <div class="grid grid-cols-2 gap-2">
          <div>
            <label for="profile-name" class="mb-1 block text-xs text-text-secondary">{i18n.t.identityName}</label>
            <input id="profile-name" class={input} bind:value={selected.name} oninput={persist} />
          </div>
          <div>
            <label for="profile-email" class="mb-1 block text-xs text-text-secondary">{i18n.t.identityEmail}</label>
            <input id="profile-email" type="email" class={input} bind:value={selected.email} oninput={persist} />
          </div>
        </div>

        <div>
          <div class="mb-1 text-xs text-text-secondary">{i18n.t.signingFormat}</div>
          <div class="grid grid-cols-3 gap-1.5">
            {#each formats as f}
              <button
                onclick={() => { selected.signingFormat = f.value; persist(); }}
                class="rounded border px-2 py-1 text-xs transition-colors {(selected.signingFormat ?? 'openpgp') === f.value
                  ? 'border-accent bg-accent text-white'
                  : 'border-border bg-bg-primary text-text-primary hover:bg-bg-hover'}"
              >
                {f.label}
              </button>
            {/each}
          </div>
        </div>
        <div>
          <label for="profile-key" class="mb-1 block text-xs text-text-secondary">{i18n.t.signingKey}</label>
          <input
            id="profile-key"
            class="{input} font-mono"
            value={selected.signingKey ?? ""}
            oninput={(e) => { selected.signingKey = e.currentTarget.value || null; persist(); }}
            placeholder={keyHint}
          />
        </div>
        <label class="flex cursor-pointer items-center gap-2 text-xs text-text-primary">
          <input type="checkbox" bind:checked={selected.sign} onchange={persist} class="accent-accent h-3 w-3" />
          {i18n.t.signByDefault}
        </label>

        <div>
          <label for="profile-ssh" class="mb-1 block text-xs text-text-secondary">{i18n.t.sshKeyPath}</label>
          <input
            id="profile-ssh"
            class="{input} font-mono"
            value={selected.sshKey ?? ""}
            oninput={(e) => { selected.sshKey = e.currentTarget.value || null; persist(); }}
            placeholder="~/.ssh/id_ed25519_work"
          />
          <p class="mt-0.5 text-[11px] text-text-muted">{i18n.t.sshKeyHint}</p>
        </div>

        <div>
          <label for="profile-patterns" class="mb-1 block text-xs text-text-secondary">{i18n.t.remotePatterns}</label>
          <textarea
            id="profile-patterns"
            rows={2}
            class="{input} resize-none font-mono"
            value={patternsText}
            oninput={(e) => setPatterns(e.currentTarget.value)}
            placeholder="github.com/acme/*"
          ></textarea>
          <p class="mt-0.5 text-[11px] text-text-muted">{i18n.t.remotePatternsHint}</p>
        </div>

        {#if problemText}
          <p class="text-xs text-yellow-400">{problemText}</p>
        {/if}

        <div class="flex items-center gap-2 pt-1">
          <button
            onclick={() => remove(selected.id)}
            aria-label={i18n.t.deleteProfile}
            title={i18n.t.deleteProfile}
            class="rounded p-1.5 text-text-secondary hover:bg-bg-hover hover:text-diff-remove"
          >
            <Trash2 size={13} />
          </button>
          <span class="flex-1"></span>
          <button
            onclick={() => apply("global")}
            disabled={!!problem || busy}
            class="inline-flex items-center gap-1 rounded border border-border bg-bg-primary px-2.5 py-1.5 text-xs text-text-primary hover:bg-bg-hover disabled:opacity-50"
          >
            <Globe size={12} />
            {i18n.t.applyGlobally}
          </button>
          <button
            onclick={() => apply("repo")}
            disabled={!!problem || busy || !repoStore.activeRepo}
            class="inline-flex items-center gap-1 rounded bg-accent px-2.5 py-1.5 text-xs font-medium text-white hover:bg-accent-hover disabled:opacity-50"
          >
            <FolderGit2 size={12} />
            {i18n.t.applyToRepo}
          </button>
        </div>
      </div>
    {/if}
  </div>
</div>
