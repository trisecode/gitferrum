<script lang="ts">
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { DIFF_TOOLS } from "$lib/services/tools";
  import { isMac } from "$lib/utils/keymap";
  import { Columns2, GitMerge, SquareTerminal } from "lucide-svelte";

  const input =
    "w-full rounded border border-border bg-bg-primary px-3 py-1.5 text-sm text-text-primary placeholder:text-text-secondary/50 focus:border-accent focus:outline-none";
  const label = "flex items-center gap-2 text-xs font-medium text-text-secondary mb-1";
</script>

<div class="space-y-4">
  <div>
    <label for="diff-tool" class={label}><Columns2 size={14} /> {i18n.t.diffToolSetting}</label>
    <select
      id="diff-tool"
      value={uiStore.diffTool}
      onchange={(e) => uiStore.setTool("diffTool", e.currentTarget.value)}
      class={input}
    >
      {#each DIFF_TOOLS as t}
        <option value={t.id}>{t.id ? t.label : i18n.t.toolFromGitConfig}</option>
      {/each}
    </select>
  </div>
  <div>
    <label for="merge-tool" class={label}><GitMerge size={14} /> {i18n.t.mergeToolSetting}</label>
    <select
      id="merge-tool"
      value={uiStore.mergeTool}
      onchange={(e) => uiStore.setTool("mergeTool", e.currentTarget.value)}
      class={input}
    >
      {#each DIFF_TOOLS.filter((t) => t.id !== "opendiff" || isMac()) as t}
        <option value={t.id}>{t.id ? t.label : i18n.t.toolFromGitConfig}</option>
      {/each}
    </select>
    <p class="mt-1 text-[11px] text-text-muted">{i18n.t.toolsHint}</p>
  </div>

  <div class="space-y-3 border-t border-border pt-4">
    <div>
      <label for="terminal-app" class={label}><SquareTerminal size={14} /> {i18n.t.externalTerminalSetting}</label>
      <input
        id="terminal-app"
        value={uiStore.terminalApp}
        onchange={(e) => uiStore.setTool("terminalApp", e.currentTarget.value.trim())}
        placeholder={isMac() ? "Terminal" : "x-terminal-emulator"}
        class={input}
      />
      <p class="mt-1 text-[11px] text-text-muted">{i18n.t.externalTerminalHint}</p>
    </div>
    <div>
      <label for="terminal-shell" class={label}>{i18n.t.terminalShellSetting}</label>
      <input
        id="terminal-shell"
        value={uiStore.terminalShell}
        onchange={(e) => uiStore.setTool("terminalShell", e.currentTarget.value.trim())}
        placeholder="$SHELL"
        class="{input} font-mono"
      />
      <p class="mt-1 text-[11px] text-text-muted">{i18n.t.terminalShellHint}</p>
    </div>
  </div>
</div>
