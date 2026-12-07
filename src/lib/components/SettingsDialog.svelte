<script lang="ts">
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { X, SlidersHorizontal, Info, GitBranch, UsersRound, Wrench, Keyboard, Sparkles, KeyRound, Plug } from "lucide-svelte";
  import GeneralSettings from "./settings/GeneralSettings.svelte";
  import GitSettings from "./settings/GitSettings.svelte";
  import ToolsSettings from "./settings/ToolsSettings.svelte";
  import AiSettings from "./settings/AiSettings.svelte";
  import ShortcutsEditor from "./settings/ShortcutsEditor.svelte";
  import ProfilesEditor from "./settings/ProfilesEditor.svelte";
  import SshKeysSettings from "./settings/SshKeysSettings.svelte";
  import IntegrationsSettings from "./settings/IntegrationsSettings.svelte";
  import AboutSettings from "./settings/AboutSettings.svelte";

  type Tab = "general" | "git" | "tools" | "ai" | "shortcuts" | "profiles" | "ssh" | "integrations" | "about";
  let activeTab = $state<Tab>(uiStore.settingsTab ?? "general");
  uiStore.settingsTab = null;

  // Another part of the app may ask for a section while Settings is open.
  $effect(() => {
    if (uiStore.settingsTab) {
      activeTab = uiStore.settingsTab;
      uiStore.settingsTab = null;
    }
  });

  interface Section {
    id: Tab;
    label: () => string;
    description: () => string;
    icon: typeof Info;
  }

  const groups: { label: () => string; sections: Section[] }[] = [
    {
      label: () => i18n.t.settingsGroupApp,
      sections: [
        { id: "general", label: () => i18n.t.general, description: () => i18n.t.settingsDescGeneral, icon: SlidersHorizontal },
        { id: "shortcuts", label: () => i18n.t.shortcuts, description: () => i18n.t.shortcutsHint, icon: Keyboard },
      ],
    },
    {
      label: () => "Git",
      sections: [
        { id: "git", label: () => "Git", description: () => i18n.t.settingsDescGit, icon: GitBranch },
        { id: "profiles", label: () => i18n.t.profiles, description: () => i18n.t.settingsDescProfiles, icon: UsersRound },
        { id: "ssh", label: () => i18n.t.sshKeys, description: () => i18n.t.settingsDescSsh, icon: KeyRound },
        { id: "tools", label: () => i18n.t.tools, description: () => i18n.t.settingsDescTools, icon: Wrench },
      ],
    },
    {
      label: () => i18n.t.settingsGroupAssist,
      sections: [
        { id: "ai", label: () => i18n.t.aiTab, description: () => i18n.t.aiIntro, icon: Sparkles },
        { id: "integrations", label: () => i18n.t.integrations, description: () => i18n.t.settingsDescIntegrations, icon: Plug },
      ],
    },
    {
      label: () => "",
      sections: [{ id: "about", label: () => i18n.t.about, description: () => i18n.t.settingsDescAbout, icon: Info }],
    },
  ];

  let current = $derived(groups.flatMap((g) => g.sections).find((s) => s.id === activeTab)!);

  function close() {
    uiStore.settingsOpen = false;
  }
</script>

<!-- Escape wherever the focus is (a button that just got disabled drops it). -->
<svelte:window onkeydown={(e) => e.key === "Escape" && !e.defaultPrevented && close()} />

<div class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
  <div
    role="dialog"
    aria-label={i18n.t.settings}
    aria-modal="true"
    tabindex="-1"
    class="flex h-[640px] max-h-full w-[900px] max-w-full overflow-hidden rounded-xl border border-border bg-bg-secondary shadow-2xl"
  >
    <!-- Navigation -->
    <nav class="flex w-[200px] shrink-0 flex-col border-r border-border bg-bg-primary/50 p-2">
      <h2 class="px-2 pb-3 pt-2 text-sm font-semibold text-text-primary">{i18n.t.settings}</h2>
      <div class="flex-1 space-y-3 overflow-y-auto">
        {#each groups as group}
          <div>
            {#if group.label()}
              <div class="px-2 pb-1 text-[10px] font-semibold uppercase tracking-wider text-text-muted">{group.label()}</div>
            {:else}
              <div class="mx-2 mb-2 border-t border-border"></div>
            {/if}
            {#each group.sections as section}
              {@const Icon = section.icon}
              {@const active = activeTab === section.id}
              <button
                onclick={() => (activeTab = section.id)}
                aria-current={active ? "page" : undefined}
                data-settings-tab={section.id}
                class="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs transition-colors
                  {active ? 'bg-accent/15 font-medium text-accent' : 'text-text-secondary hover:bg-bg-hover hover:text-text-primary'}"
              >
                <Icon size={14} />
                {section.label()}
              </button>
            {/each}
          </div>
        {/each}
      </div>
    </nav>

    <!-- Section -->
    <div class="flex min-w-0 flex-1 flex-col">
      <header class="flex items-start gap-3 border-b border-border px-6 py-4">
        <div class="min-w-0 flex-1">
          <h2 class="text-base font-semibold text-text-primary">{current.label()}</h2>
          <p class="mt-0.5 text-xs text-text-muted">{current.description()}</p>
        </div>
        <button
          onclick={close}
          aria-label={i18n.t.close}
          title={i18n.t.close}
          class="rounded-md p-1.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary"
        >
          <X size={15} />
        </button>
      </header>

      <div class="flex-1 overflow-y-auto px-6 py-5">
        {#key activeTab}
          {#if activeTab === "general"}
            <GeneralSettings />
          {:else if activeTab === "git"}
            <GitSettings />
          {:else if activeTab === "tools"}
            <ToolsSettings />
          {:else if activeTab === "ai"}
            <AiSettings />
          {:else if activeTab === "shortcuts"}
            <ShortcutsEditor />
          {:else if activeTab === "profiles"}
            <ProfilesEditor />
          {:else if activeTab === "ssh"}
            <SshKeysSettings />
          {:else if activeTab === "integrations"}
            <IntegrationsSettings />
          {:else}
            <AboutSettings />
          {/if}
        {/key}
      </div>
    </div>
  </div>
</div>
