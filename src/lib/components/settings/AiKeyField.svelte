<script lang="ts">
  import { onMount } from "svelte";
  import { aiStore } from "$lib/stores/ai.svelte";
  import { aiSetKey, aiClearKey } from "$lib/services/git";
  import { aiErrorMessage } from "$lib/services/ai";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { Check } from "lucide-svelte";
  import { input, primaryButton, secondaryButton } from "./styles";

  /** The key of one provider ("anthropic" or "openai:<id>"). */
  let { provider, optional = false, inputId }: { provider: string; optional?: boolean; inputId: string } = $props();

  let key = $state("");
  let saving = $state(false);
  let status = $derived(aiStore.keys[provider]);

  onMount(() => {
    void aiStore.refreshKey(provider);
  });

  async function save() {
    const slot = aiStore.slot(provider);
    if (!slot || !key.trim()) return;
    saving = true;
    try {
      await aiSetKey(slot, key.trim());
      key = "";
      await aiStore.refreshKey(provider);
      toastStore.success(i18n.t.aiKeySaved);
    } catch (e) {
      toastStore.error(aiErrorMessage(e, false));
    } finally {
      saving = false;
    }
  }

  async function remove() {
    const slot = aiStore.slot(provider);
    if (slot) await aiClearKey(slot).catch(() => {});
    await aiStore.refreshKey(provider);
  }
</script>

<div class="space-y-1.5">
  <form class="flex gap-1.5" onsubmit={(e) => (e.preventDefault(), save())}>
    <input
      id={inputId}
      type="password"
      autocomplete="off"
      spellcheck="false"
      bind:value={key}
      placeholder={status?.configured ? i18n.t.aiReplaceKey : optional ? i18n.t.aiKeyOptional : "sk-…"}
      class={input}
    />
    <button type="submit" disabled={!key.trim() || saving} class={primaryButton}>{i18n.t.save}</button>
  </form>
  {#if status?.configured}
    <div data-ai-key-status class="flex items-center gap-1.5 text-[11px] text-diff-add">
      <Check size={11} />
      {status.source === "env" ? i18n.t.aiKeyFromEnv : i18n.t.aiKeyStored}
      {#if status.source === "store"}
        <button type="button" onclick={remove} class="{secondaryButton} ml-auto !px-2 !py-0.5 text-[11px]">{i18n.t.aiRemoveKey}</button>
      {/if}
    </div>
  {/if}
</div>
