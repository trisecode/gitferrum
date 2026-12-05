<script lang="ts">
  import { onMount } from "svelte";
  import { aiStore, AI_MODELS } from "$lib/stores/ai.svelte";
  import { aiSetKey, aiClearKey } from "$lib/services/git";
  import { aiErrorMessage } from "$lib/services/ai";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { open } from "@tauri-apps/plugin-shell";
  import { KeyRound, Sparkles, Check } from "lucide-svelte";

  const input =
    "w-full rounded border border-border bg-bg-primary px-3 py-1.5 text-sm text-text-primary placeholder:text-text-secondary/50 focus:border-accent focus:outline-none";
  const label = "flex items-center gap-2 text-xs font-medium text-text-secondary mb-1";

  let key = $state("");
  let saving = $state(false);

  onMount(() => {
    void aiStore.refresh();
  });

  async function save() {
    if (!key.trim()) return;
    saving = true;
    try {
      await aiSetKey(key.trim());
      key = "";
      await aiStore.refresh();
      toastStore.success(i18n.t.aiKeySaved);
    } catch (e) {
      toastStore.error(aiErrorMessage(e));
    } finally {
      saving = false;
    }
  }

  async function remove() {
    await aiClearKey().catch(() => {});
    await aiStore.refresh();
  }
</script>

<div class="space-y-4">
  <p class="text-[11px] text-text-muted">{i18n.t.aiIntro}</p>
  <div>
    <label for="ai-key" class={label}><KeyRound size={14} /> {i18n.t.aiApiKey}</label>
    {#if aiStore.status?.configured}
      <div data-ai-key-status class="mb-2 flex items-center gap-2 text-xs text-diff-add">
        <Check size={12} />
        {aiStore.status.source === "env" ? i18n.t.aiKeyFromEnv : i18n.t.aiKeyStored}
        {#if aiStore.status.source === "store"}
          <button onclick={remove} class="ml-auto rounded px-1.5 py-0.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary">
            {i18n.t.aiRemoveKey}
          </button>
        {/if}
      </div>
    {/if}
    <form class="flex gap-2" onsubmit={(e) => (e.preventDefault(), save())}>
      <input
        id="ai-key"
        type="password"
        autocomplete="off"
        spellcheck="false"
        bind:value={key}
        placeholder={aiStore.status?.configured ? i18n.t.aiReplaceKey : "sk-ant-…"}
        class={input}
      />
      <button
        type="submit"
        disabled={!key.trim() || saving}
        class="shrink-0 rounded bg-accent px-3 py-1.5 text-xs font-medium text-white hover:bg-accent-hover disabled:opacity-40"
      >{i18n.t.save}</button>
    </form>
    <p class="mt-1 text-[11px] text-text-muted">
      {i18n.t.aiKeyHint}
      <button class="text-accent hover:underline" onclick={() => open("https://platform.claude.com/settings/keys")}>platform.claude.com</button>
    </p>
  </div>

  <div>
    <label for="ai-model" class={label}><Sparkles size={14} /> {i18n.t.aiModel}</label>
    <select id="ai-model" value={aiStore.model} onchange={(e) => aiStore.setModel(e.currentTarget.value)} class={input}>
      {#each AI_MODELS as m}
        <option value={m.id}>{m.label}</option>
      {/each}
    </select>
    <p class="mt-1 text-[11px] text-text-muted">{i18n.t.aiModelHint}</p>
  </div>
</div>
