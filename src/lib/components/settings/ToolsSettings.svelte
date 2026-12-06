<script lang="ts">
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { DIFF_TOOLS } from "$lib/services/tools";
  import { isMac } from "$lib/utils/keymap";
  import SettingsCard from "./SettingsCard.svelte";
  import SettingRow from "./SettingRow.svelte";
  import { input } from "./styles";
</script>

<div class="space-y-4">
  <SettingsCard title={i18n.t.externalTools} description={i18n.t.toolsHint}>
    <SettingRow label={i18n.t.diffToolSetting} for="diff-tool">
      <select id="diff-tool" value={uiStore.diffTool} onchange={(e) => uiStore.setTool("diffTool", e.currentTarget.value)} class={input}>
        {#each DIFF_TOOLS as t}
          <option value={t.id}>{t.id ? t.label : i18n.t.toolFromGitConfig}</option>
        {/each}
      </select>
    </SettingRow>
    <SettingRow label={i18n.t.mergeToolSetting} for="merge-tool">
      <select id="merge-tool" value={uiStore.mergeTool} onchange={(e) => uiStore.setTool("mergeTool", e.currentTarget.value)} class={input}>
        {#each DIFF_TOOLS.filter((t) => t.id !== "opendiff" || isMac()) as t}
          <option value={t.id}>{t.id ? t.label : i18n.t.toolFromGitConfig}</option>
        {/each}
      </select>
    </SettingRow>
    <SettingRow label={i18n.t.editorSetting} hint={i18n.t.editorHint} for="editor-app">
      <input
        id="editor-app"
        value={uiStore.editorApp}
        onchange={(e) => uiStore.setTool("editorApp", e.currentTarget.value.trim())}
        placeholder={isMac() ? "Visual Studio Code" : "code"}
        class={input}
      />
    </SettingRow>
  </SettingsCard>

  <SettingsCard title={i18n.t.terminalSettings}>
    <SettingRow label={i18n.t.externalTerminalSetting} hint={i18n.t.externalTerminalHint} for="terminal-app">
      <input
        id="terminal-app"
        value={uiStore.terminalApp}
        onchange={(e) => uiStore.setTool("terminalApp", e.currentTarget.value.trim())}
        placeholder={isMac() ? "Terminal" : "x-terminal-emulator"}
        class={input}
      />
    </SettingRow>
    <SettingRow label={i18n.t.terminalShellSetting} hint={i18n.t.terminalShellHint} for="terminal-shell">
      <input
        id="terminal-shell"
        value={uiStore.terminalShell}
        onchange={(e) => uiStore.setTool("terminalShell", e.currentTarget.value.trim())}
        placeholder="$SHELL"
        class="{input} font-mono"
      />
    </SettingRow>
  </SettingsCard>
</div>
