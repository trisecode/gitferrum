<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { aiStore, CLIS, CLI_KINDS, ANTHROPIC_MODELS, OPENAI_PRESETS, COMMIT_LANGUAGES, type CommitLanguage, type CustomProvider } from "$lib/stores/ai.svelte";
  import { aiListModels } from "$lib/services/git";
  import { aiErrorMessage, isCancelled, testProvider } from "$lib/services/ai";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { open } from "@tauri-apps/plugin-shell";
  import { Terminal, KeyRound, Server, Plus, Trash2, RefreshCw, ChevronDown, ChevronRight, CircleCheck, CircleAlert, Loader2, Plug } from "lucide-svelte";
  import SettingsCard from "./SettingsCard.svelte";
  import AiKeyField from "./AiKeyField.svelte";
  import SettingRow from "./SettingRow.svelte";
  import AiWorking from "$lib/components/ai/AiWorking.svelte";

  /** Language names in their own language. */
  const LANGUAGE_NAMES: Record<string, string> = {
    en: "English",
    es: "Español",
    pt: "Português",
    fr: "Français",
    de: "Deutsch",
    it: "Italiano",
  };

  function languageLabel(l: CommitLanguage): string {
    if (l === "auto") return i18n.t.aiLanguageAuto;
    if (l === "app") return i18n.t.aiLanguageApp(LANGUAGE_NAMES[i18n.locale] ?? i18n.locale);
    return LANGUAGE_NAMES[l];
  }
  import { input, primaryButton, secondaryButton } from "./styles";

  /** Providers whose settings are open (the active one always is). */
  let expanded = $state(new Set<string>());
  let addOpen = $state(false);
  let testing = $state<string | null>(null);
  let testResult = $state<{ id: string; ok: boolean; text: string } | null>(null);
  let models = $state<Record<string, string[]>>({});
  let loadingModels = $state<string | null>(null);
  let detecting = $state(false);

  onMount(() => {
    void redetect();
  });

  async function redetect() {
    detecting = true;
    await aiStore.detect();
    detecting = false;
  }

  function isOpen(id: string) {
    return aiStore.active === id || expanded.has(id);
  }

  function toggle(id: string) {
    const next = new Set(expanded);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    expanded = next;
  }

  async function test(id: string) {
    const spec = aiStore.spec(id);
    if (!spec) return;
    testing = id;
    testResult = null;
    try {
      const text = await testProvider(spec);
      testResult = { id, ok: true, text: text.trim().slice(0, 80) };
    } catch (e) {
      if (!isCancelled(e)) testResult = { id, ok: false, text: aiErrorMessage(e, false) };
    } finally {
      testing = null;
    }
  }

  function add(preset: { name: string; baseUrl: string }) {
    const p = aiStore.addCustom(preset);
    addOpen = false;
    aiStore.setActive(`openai:${p.id}`);
  }

  async function loadModels(p: CustomProvider) {
    loadingModels = p.id;
    try {
      const list = await aiListModels(p.id, p.baseUrl);
      models = { ...models, [p.id]: list };
      if (list.length === 0) toastStore.show(i18n.t.aiNoModels);
    } catch (e) {
      toastStore.error(aiErrorMessage(e, false));
    } finally {
      loadingModels = null;
    }
  }

  function setCli(kind: keyof typeof CLIS, patch: Partial<{ model: string; path: string }>) {
    aiStore.cli = { ...aiStore.cli, [kind]: { ...aiStore.cli[kind], ...patch } };
    aiStore.save();
  }
</script>

{#snippet provider(id: string, title: string, subtitle: string, status: Snippet, body: Snippet, extra?: Snippet)}
  {@const active = aiStore.active === id}
  <div data-ai-provider={id} class="transition-colors {active ? 'bg-accent/5' : ''}">
    <div class="flex items-center gap-3 px-4 py-2.5">
      <input
        type="radio"
        name="ai-provider"
        checked={active}
        onchange={() => aiStore.setActive(id)}
        aria-label={i18n.t.aiUseProvider(title)}
        class="h-3.5 w-3.5 shrink-0 accent-accent"
      />
      <button type="button" onclick={() => toggle(id)} class="flex min-w-0 flex-1 items-center gap-2 text-left">
        <div class="min-w-0 flex-1">
          <div class="flex items-center gap-2 text-xs font-medium text-text-primary">
            {title}
            {#if active}<span class="rounded bg-accent/15 px-1.5 py-px text-[10px] font-medium text-accent">{i18n.t.aiActive}</span>{/if}
          </div>
          <div class="truncate text-[11px] text-text-muted">{subtitle}</div>
        </div>
        {@render status()}
        {#if isOpen(id)}<ChevronDown size={13} class="text-text-muted" />{:else}<ChevronRight size={13} class="text-text-muted" />{/if}
      </button>
    </div>
    {#if isOpen(id)}
      <div class="space-y-3 px-4 pb-3 pl-11">
        {@render body()}
        <div class="flex items-center gap-2">
          {#if testing === id}
            <AiWorking label={i18n.t.aiTesting} />
          {:else}
            <button type="button" onclick={() => test(id)} disabled={testing !== null} data-ai-test class={secondaryButton}>
              <Plug size={12} />
              {i18n.t.aiTestProvider}
            </button>
          {/if}
          {#if testResult?.id === id}
            <span data-ai-test-result class="min-w-0 flex-1 whitespace-pre-wrap text-[11px] {testResult.ok ? 'text-diff-add' : 'text-diff-remove'}">
              {testResult.ok ? i18n.t.aiTestOk(testResult.text) : testResult.text}
            </span>
          {/if}
          {#if extra}<div class="ml-auto shrink-0">{@render extra()}</div>{/if}
        </div>
      </div>
    {/if}
  </div>
{/snippet}

{#snippet field(label: string, forId: string, control: Snippet, hint?: string)}
  <div class="grid grid-cols-[110px_1fr] items-start gap-3">
    <label for={forId} class="pt-1.5 text-[11px] font-medium text-text-secondary">{label}</label>
    <div>
      {@render control()}
      {#if hint}<p class="mt-1 text-[11px] leading-snug text-text-muted">{hint}</p>{/if}
    </div>
  </div>
{/snippet}

  {#snippet anthropicStatus()}
    {#if aiStore.keys["anthropic"]?.configured}
      <span class="flex shrink-0 items-center gap-1 text-[11px] text-diff-add"><KeyRound size={12} />{i18n.t.aiKeyStored}</span>
    {/if}
  {/snippet}
  {#snippet anthropicBody()}
    {#snippet keyField()}<AiKeyField provider="anthropic" inputId="ai-key-anthropic" />{/snippet}
    {@render field(i18n.t.aiApiKey, "ai-key-anthropic", keyField, i18n.t.aiKeyHint)}
    {#snippet modelSelect()}
      <select
        id="ai-model-anthropic"
        value={aiStore.anthropicModel}
        onchange={(e) => {
          aiStore.anthropicModel = e.currentTarget.value;
          aiStore.save();
        }}
        class={input}
      >
        {#each ANTHROPIC_MODELS as m}<option value={m.id}>{m.label}</option>{/each}
      </select>
    {/snippet}
    {@render field(i18n.t.aiModel, "ai-model-anthropic", modelSelect, i18n.t.aiModelHint)}
  {/snippet}

<div class="space-y-4">
  <!-- Subscriptions -->
  <SettingsCard title={i18n.t.aiSubscriptions} description={i18n.t.aiSubscriptionsHint}>
    {#snippet actions()}
      <button type="button" onclick={redetect} disabled={detecting} class="{secondaryButton} !py-1" title={i18n.t.aiDetectAgain}>
        <RefreshCw size={11} class={detecting ? "animate-spin" : ""} />
        {i18n.t.aiDetectAgain}
      </button>
    {/snippet}
    {#each CLI_KINDS as kind}
      {@const info = CLIS[kind]}
      {@const found = aiStore.installed(kind)}
      {#snippet status()}
        {#if aiStore.clis === null}
          <Loader2 size={12} class="animate-spin text-text-muted" />
        {:else if found}
          <span data-cli-status="found" class="flex shrink-0 items-center gap-1 text-[11px] text-diff-add" title={found.path ?? ""}>
            <CircleCheck size={12} />{found.version ?? i18n.t.aiInstalled}
          </span>
        {:else}
          <span data-cli-status="missing" class="flex shrink-0 items-center gap-1 text-[11px] text-text-muted"><CircleAlert size={12} />{i18n.t.aiNotInstalled}</span>
        {/if}
      {/snippet}
      {#snippet body()}
        {#if aiStore.clis !== null && !found}
          <p class="text-[11px] text-text-muted">
            {i18n.t.aiCliInstallHint(info.name)}
            <button type="button" class="text-accent hover:underline" onclick={() => open(info.install)}>{info.install.replace("https://", "")}</button>
          </p>
        {/if}
        <p class="flex items-center gap-1.5 text-[11px] text-text-muted">
          <Terminal size={11} />
          {i18n.t.aiCliLogin}
          <code class="rounded bg-bg-tertiary px-1.5 py-px font-mono text-text-primary">{info.login}</code>
        </p>
        {#snippet modelInput()}
          <input
            id="cli-model-{kind}"
            list="cli-models-{kind}"
            value={aiStore.cli[kind].model}
            onchange={(e) => setCli(kind, { model: e.currentTarget.value.trim() })}
            placeholder={i18n.t.aiCliDefaultModel}
            class={input}
          />
          <datalist id="cli-models-{kind}">
            {#each info.models as m}<option value={m}></option>{/each}
          </datalist>
        {/snippet}
        {@render field(i18n.t.aiModel, `cli-model-${kind}`, modelInput)}
        {#snippet pathInput()}
          <input
            id="cli-path-{kind}"
            value={aiStore.cli[kind].path}
            onchange={(e) => {
              setCli(kind, { path: e.currentTarget.value.trim() });
              void redetect();
            }}
            placeholder={found?.path ?? kind}
            class={input}
          />
        {/snippet}
        {@render field(i18n.t.aiCliPath, `cli-path-${kind}`, pathInput, i18n.t.aiCliPathHint)}
      {/snippet}
      {@render provider(`cli:${kind}`, info.name, info.plan, status, body)}
    {/each}
  </SettingsCard>

  <!-- Anthropic API -->
  <SettingsCard title={i18n.t.aiApiKeys} description={i18n.t.aiApiKeysHint}>
    {@render provider("anthropic", "Anthropic API", "api.anthropic.com", anthropicStatus, anthropicBody)}
  </SettingsCard>

  <!-- OpenAI-compatible -->
  <SettingsCard title={i18n.t.aiCustomProviders} description={i18n.t.aiCustomProvidersHint}>
    {#snippet actions()}
      <div class="relative">
        <button type="button" onclick={() => (addOpen = !addOpen)} data-ai-add-provider class="{primaryButton} !py-1">
          <Plus size={12} />
          {i18n.t.aiAddProvider}
        </button>
        {#if addOpen}
          <div class="absolute right-0 top-full z-10 mt-1 w-56 overflow-hidden rounded-md border border-border bg-bg-secondary py-1 shadow-xl">
            {#each OPENAI_PRESETS as preset}
              <button type="button" onclick={() => add(preset)} class="flex w-full items-center justify-between px-3 py-1.5 text-left text-xs text-text-primary hover:bg-bg-hover">
                {preset.name}
                {#if preset.local}<span class="text-[10px] text-text-muted">{i18n.t.aiLocal}</span>{/if}
              </button>
            {/each}
            <div class="my-1 border-t border-border"></div>
            <button type="button" onclick={() => add({ name: i18n.t.aiCustomName, baseUrl: "" })} class="w-full px-3 py-1.5 text-left text-xs text-text-primary hover:bg-bg-hover">
              {i18n.t.aiOtherCompatible}
            </button>
          </div>
        {/if}
      </div>
    {/snippet}
    {#if aiStore.custom.length === 0}
      <p class="px-4 py-4 text-center text-[11px] text-text-muted">{i18n.t.aiNoCustomProviders}</p>
    {/if}
    {#each aiStore.custom as p (p.id)}
      {@const id = `openai:${p.id}`}
      {#snippet status()}
        {#if p.model}<span class="max-w-[160px] shrink-0 truncate font-mono text-[11px] text-text-muted">{p.model}</span>{/if}
      {/snippet}
      {#snippet body()}
        {#snippet nameInput()}
          <input id="ai-name-{p.id}" value={p.name} onchange={(e) => aiStore.updateCustom(p.id, { name: e.currentTarget.value.trim() || p.name })} class={input} />
        {/snippet}
        {@render field(i18n.t.aiProviderName, `ai-name-${p.id}`, nameInput)}
        {#snippet urlInput()}
          <input
            id="ai-url-{p.id}"
            value={p.baseUrl}
            onchange={(e) => {
              aiStore.updateCustom(p.id, { baseUrl: e.currentTarget.value.trim() });
              void aiStore.refreshKey(id);
            }}
            placeholder="https://api.example.com/v1"
            class={input}
          />
        {/snippet}
        {@render field(i18n.t.aiBaseUrl, `ai-url-${p.id}`, urlInput, i18n.t.aiBaseUrlHint)}
        {#snippet keyField()}<AiKeyField provider={id} optional inputId="ai-key-{p.id}" />{/snippet}
        {@render field(i18n.t.aiApiKey, `ai-key-${p.id}`, keyField)}
        {#snippet modelInput()}
          <div class="flex gap-1.5">
            <input
              id="ai-model-{p.id}"
              list="ai-models-{p.id}"
              value={p.model}
              onchange={(e) => aiStore.updateCustom(p.id, { model: e.currentTarget.value.trim() })}
              placeholder="gpt-5, llama3.3…"
              class={input}
            />
            <button type="button" onclick={() => loadModels(p)} disabled={!p.baseUrl || loadingModels === p.id} class={secondaryButton} title={i18n.t.aiLoadModels}>
              <RefreshCw size={12} class={loadingModels === p.id ? "animate-spin" : ""} />
              {i18n.t.aiLoadModels}
            </button>
          </div>
          <datalist id="ai-models-{p.id}">
            {#each models[p.id] ?? [] as m}<option value={m}></option>{/each}
          </datalist>
        {/snippet}
        {@render field(i18n.t.aiModel, `ai-model-${p.id}`, modelInput)}
      {/snippet}
      {#snippet remove()}
        <button type="button" onclick={() => aiStore.removeCustom(p.id)} class="{secondaryButton} hover:!text-diff-remove">
          <Trash2 size={12} />
          {i18n.t.aiRemoveProvider}
        </button>
      {/snippet}
      {@render provider(id, p.name, p.baseUrl || i18n.t.aiNoBaseUrl, status, body, remove)}
    {/each}
  </SettingsCard>

  <!-- What the assistant writes -->
  <SettingsCard title={i18n.t.aiWriting} description={i18n.t.aiWritingHint}>
    <SettingRow label={i18n.t.aiCommitLanguage} hint={i18n.t.aiCommitLanguageHint} for="ai-commit-language">
      <select
        id="ai-commit-language"
        value={aiStore.commitLanguage}
        onchange={(e) => {
          aiStore.commitLanguage = e.currentTarget.value as CommitLanguage;
          aiStore.save();
        }}
        class={input}
      >
        {#each COMMIT_LANGUAGES as l}<option value={l}>{languageLabel(l)}</option>{/each}
      </select>
    </SettingRow>
  </SettingsCard>

  <p class="flex items-start gap-1.5 text-[11px] leading-snug text-text-muted">
    <Server size={12} class="mt-px shrink-0" />
    {i18n.t.aiPrivacyNote}
  </p>
</div>
