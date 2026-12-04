<script lang="ts">
  import { Terminal } from "@xterm/xterm";
  import { FitAddon } from "@xterm/addon-fit";
  import "@xterm/xterm/css/xterm.css";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { terminalStore } from "$lib/stores/terminal.svelte";
  import { themeStore } from "$lib/stores/theme.svelte";
  import { errorMessage } from "$lib/services/network";
  import { openRepoInTerminal } from "$lib/services/tools";
  import { Plus, X, SquareTerminal, SquareArrowOutUpRight, ChevronDown } from "lucide-svelte";
  import { tick } from "svelte";

  let repoPath = $derived(repoStore.activeRepo?.repoPath ?? null);
  let sessions = $derived(repoPath ? terminalStore.forRepo(repoPath) : []);
  let activeId = $derived(repoPath ? terminalStore.active[repoPath] : undefined);

  /** xterm per session, created when its container first mounts. */
  const terms = new Map<number, { term: Terminal; fit: FitAddon }>();
  let host = $state<HTMLDivElement | null>(null);
  let starting = false;

  function cssVar(name: string) {
    return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  }

  function theme() {
    return {
      background: cssVar("--color-bg-primary"),
      foreground: cssVar("--color-text-primary"),
      cursor: cssVar("--color-accent"),
      selectionBackground: `${cssVar("--color-accent")}55`,
    };
  }

  /** Mount the xterm of a session into its container (Svelte action). */
  function mount(node: HTMLDivElement, id: number) {
    const term = new Terminal({
      fontFamily: cssVar("--font-mono") || "monospace",
      fontSize: 12,
      cursorBlink: true,
      allowProposedApi: false,
      scrollback: 5000,
      theme: theme(),
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(node);
    terms.set(id, { term, fit });
    term.onData((d) => terminalStore.write(id, d));
    term.onResize(({ cols, rows }) => terminalStore.resize(id, cols, rows));
    terminalStore.attach(id, (d) => term.write(d));
    requestAnimationFrame(() => {
      fitActive();
      if (id === activeId) term.focus();
    });
    return {
      destroy() {
        terminalStore.detach(id);
        term.dispose();
        terms.delete(id);
      },
    };
  }

  function fitActive() {
    if (activeId === undefined) return;
    const t = terms.get(activeId);
    if (!t || !t.term.element?.offsetParent) return;
    try {
      t.fit.fit();
    } catch {
      // Not laid out yet.
    }
  }

  /** Columns / rows that fit the panel before any xterm exists. */
  function initialSize() {
    const w = host?.clientWidth ?? 800;
    const h = host?.clientHeight ?? 200;
    return { cols: Math.max(20, Math.floor(w / 7.2)), rows: Math.max(5, Math.floor(h / 17)) };
  }

  async function newSession() {
    if (!repoPath || starting) return;
    starting = true;
    try {
      const { cols, rows } = initialSize();
      await terminalStore.open(repoPath, cols, rows, uiStore.terminalShell);
    } catch (e) {
      toastStore.error(errorMessage(e));
    } finally {
      starting = false;
    }
  }

  // Opening the panel on a repository without a shell starts one.
  $effect(() => {
    if (repoPath && sessions.length === 0) newSession();
  });

  // Switching tabs or repositories: fit and focus the visible one.
  $effect(() => {
    const id = activeId;
    if (id === undefined) return;
    tick().then(() => {
      fitActive();
      terms.get(id)?.term.focus();
    });
  });

  // Follow the panel's size.
  $effect(() => {
    if (!host) return;
    const ro = new ResizeObserver(() => fitActive());
    ro.observe(host);
    return () => ro.disconnect();
  });

  // Follow the app theme.
  $effect(() => {
    void themeStore.resolved;
    requestAnimationFrame(() => {
      for (const { term } of terms.values()) term.options.theme = theme();
    });
  });

  /** Closing the last shell hides the panel instead of starting a new one. */
  function closeTab(id: number) {
    if (sessions.length === 1) uiStore.terminalOpen = false;
    terminalStore.close(id);
  }

  function select(id: number) {
    if (repoPath) terminalStore.active = { ...terminalStore.active, [repoPath]: id };
  }

  // Drag the top edge to resize.
  let drag: { y: number; h: number } | null = null;
  function startDrag(e: PointerEvent) {
    drag = { y: e.clientY, h: uiStore.terminalHeight };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }
  function onDrag(e: PointerEvent) {
    if (drag) uiStore.setTerminalHeight(drag.h + drag.y - e.clientY);
  }
</script>

<section
  data-terminal-panel
  aria-label={i18n.t.terminal}
  class="relative flex shrink-0 flex-col border-t border-border bg-bg-primary"
  style:height="{uiStore.terminalHeight}px"
>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="absolute -top-[3px] left-0 right-0 z-10 h-[6px] cursor-row-resize hover:bg-accent/50"
    onpointerdown={startDrag}
    onpointermove={onDrag}
    onpointerup={() => (drag = null)}
  ></div>
  <div class="flex items-center gap-1 border-b border-border bg-bg-secondary px-2 py-0.5 text-xs">
    <SquareTerminal size={12} class="shrink-0 text-text-muted" />
    <div class="flex min-w-0 flex-1 items-center gap-0.5 overflow-x-auto">
      {#each sessions as s (s.id)}
        <div
          class="group/tab flex shrink-0 items-center gap-1 rounded px-2 py-0.5"
          class:bg-bg-tertiary={s.id === activeId}
          class:text-text-primary={s.id === activeId}
          class:text-text-muted={s.id !== activeId}
        >
          <button data-terminal-tab={s.id} onclick={() => select(s.id)} class:line-through={s.exited}>{s.title}</button>
          <button
            onclick={() => closeTab(s.id)}
            title={i18n.t.closeTerminal}
            aria-label={i18n.t.closeTerminal}
            class="rounded opacity-0 hover:text-text-primary group-hover/tab:opacity-100"
          ><X size={10} /></button>
        </div>
      {/each}
      <button onclick={newSession} title={i18n.t.newTerminal} aria-label={i18n.t.newTerminal} class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary">
        <Plus size={12} />
      </button>
    </div>
    <button onclick={() => openRepoInTerminal()} title={i18n.t.openExternalTerminal} aria-label={i18n.t.openExternalTerminal} class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary">
      <SquareArrowOutUpRight size={12} />
    </button>
    <button onclick={() => (uiStore.terminalOpen = false)} title={i18n.t.hideTerminal} aria-label={i18n.t.hideTerminal} class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary">
      <ChevronDown size={13} />
    </button>
  </div>
  <div bind:this={host} class="relative min-h-0 flex-1">
    {#each terminalStore.sessions as s (s.id)}
      <div
        data-terminal={s.id}
        class="absolute inset-0 px-2 pt-1"
        class:hidden={s.id !== activeId || s.repoPath !== repoPath}
        use:mount={s.id}
      ></div>
    {/each}
    {#if sessions.length > 0 && sessions.find((s) => s.id === activeId)?.exited}
      <div class="absolute bottom-2 right-3 rounded bg-bg-tertiary px-2 py-1 text-[11px] text-text-muted">{i18n.t.terminalExited}</div>
    {/if}
  </div>
</section>
