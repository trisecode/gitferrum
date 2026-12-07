<script lang="ts">
  import { networkStore } from "$lib/stores/network.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { networkLabel } from "$lib/services/network";
  import { KeyRound, X } from "lucide-svelte";

  let request = $derived(networkStore.credentialRequest);
  let username = $state(networkStore.credentialRequest?.username ?? "");
  let password = $state("");
  let remember = $state(true);

  function cancel() {
    request?.resolve(null);
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!request || !username.trim() || !password) return;
    request.resolve({ username: username.trim(), password, remember });
  }
</script>

{#if request}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="fixed inset-0 z-[60] flex items-center justify-center bg-black/50"
    onkeydown={(e) => {
      if (e.key !== "Escape") return;
      // Only this dialog: not Settings behind it.
      e.preventDefault();
      cancel();
    }}
  >
    <form onsubmit={submit} class="w-[440px] rounded-lg border border-border bg-bg-secondary shadow-2xl">
      <div class="flex items-center gap-2 border-b border-border px-4 py-3">
        <KeyRound size={16} class="text-accent" />
        <span class="text-sm font-semibold text-text-primary">{i18n.t.authTitle}</span>
        <div class="flex-1"></div>
        <button type="button" onclick={cancel} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary">
          <X size={14} />
        </button>
      </div>

      <div class="space-y-3 p-4">
        <p class="text-xs text-text-secondary">{i18n.t.authMessage(networkLabel(request.kind))}</p>
        {#if request.retry}
          <p class="rounded border border-diff-remove/40 bg-diff-remove-bg px-2 py-1 text-xs text-diff-remove">{i18n.t.authRetry}</p>
        {/if}
        <p class="max-h-16 overflow-y-auto whitespace-pre-wrap break-all font-mono text-[11px] text-text-muted">{request.detail}</p>
        <div>
          <label for="cred-user" class="mb-1 block text-xs font-medium text-text-secondary">{i18n.t.username}</label>
          <!-- svelte-ignore a11y_autofocus -->
          <input
            id="cred-user"
            bind:value={username}
            autocomplete="username"
            autofocus={!username}
            class="w-full rounded border border-border bg-bg-primary px-3 py-1.5 text-sm text-text-primary focus:border-accent focus:outline-none"
          />
        </div>
        <div>
          <label for="cred-pass" class="mb-1 block text-xs font-medium text-text-secondary">{i18n.t.passwordOrToken}</label>
          <!-- svelte-ignore a11y_autofocus -->
          <input
            id="cred-pass"
            type="password"
            bind:value={password}
            autocomplete="current-password"
            autofocus={!!username}
            class="w-full rounded border border-border bg-bg-primary px-3 py-1.5 text-sm text-text-primary focus:border-accent focus:outline-none"
          />
          <p class="mt-1 text-[11px] text-text-muted">{i18n.t.authTokenHint}</p>
        </div>
        <label class="flex items-center gap-2 text-xs text-text-secondary">
          <input type="checkbox" bind:checked={remember} class="accent-accent" />
          {i18n.t.rememberCredentials}
        </label>
      </div>

      <div class="flex items-center justify-end gap-2 border-t border-border px-4 py-2">
        <button type="button" onclick={cancel} class="rounded px-3 py-1.5 text-sm text-text-secondary hover:bg-bg-hover">{i18n.t.cancel}</button>
        <button
          type="submit"
          disabled={!username.trim() || !password}
          class="rounded bg-accent px-3 py-1.5 text-sm font-medium text-white hover:bg-accent-hover disabled:opacity-50"
        >
          {i18n.t.signIn}
        </button>
      </div>
    </form>
  </div>
{/if}
