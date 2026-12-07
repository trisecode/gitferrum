<script lang="ts">
  import { onMount, onDestroy, untrack } from "svelte";
  import { EditorView, keymap } from "@codemirror/view";
  import { EditorState, Compartment, Prec, type Text } from "@codemirror/state";
  import { basicSetup } from "codemirror";
  import { indentWithTab } from "@codemirror/commands";
  import { LanguageDescription, syntaxHighlighting } from "@codemirror/language";
  import { languages } from "@codemirror/language-data";
  import { classHighlighter } from "@lezer/highlight";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { editorDrafts } from "$lib/stores/editor.svelte";
  import { readWorkFile, writeWorkFile } from "$lib/services/git";
  import { refreshRepo, openWorkingDiff } from "$lib/services/repo-actions";
  import { openFileInEditor } from "$lib/services/tools";
  import type { WorkFile } from "$lib/types";
  import { Save, Undo2, GitCompareArrows, Loader2, SquareArrowOutUpRight, TriangleAlert } from "lucide-svelte";

  /** Edit a file of the working copy: syntax colors, search (Mod+F), save (Mod+S). */
  let { path }: { path: string } = $props();

  const repoPath = untrack(() => repoStore.activeRepo!.repoPath);
  let host = $state<HTMLDivElement | null>(null);
  let view: EditorView | null = null;
  const language = new Compartment();

  let file = $state<WorkFile | null>(null);
  let error = $state<string | null>(null);
  /** The file as last read or saved; the edit is unsaved while it differs. */
  let saved: Text | null = null;
  let stamp = "";
  let dirty = $state(false);
  let saving = $state(false);
  /** Someone else changed the file while there were unsaved edits here. */
  let diskChanged = $state(false);
  /** Unsaved edits from an earlier visit were put back. */
  let restored = $state(false);

  const theme = EditorView.theme({
    "&": { height: "100%", fontSize: "12px", backgroundColor: "var(--color-bg-primary)", color: "var(--color-text-primary)" },
    ".cm-scroller": { fontFamily: "var(--font-mono)", lineHeight: "1.55" },
    ".cm-gutters": { backgroundColor: "var(--color-bg-secondary)", color: "var(--color-text-muted)", borderRight: "1px solid var(--color-border)" },
    ".cm-activeLine": { backgroundColor: "color-mix(in srgb, var(--color-bg-hover) 45%, transparent)" },
    ".cm-activeLineGutter": { backgroundColor: "var(--color-bg-hover)", color: "var(--color-text-secondary)" },
    ".cm-cursor": { borderLeftColor: "var(--color-accent)" },
    "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection": {
      backgroundColor: "color-mix(in srgb, var(--color-accent) 28%, transparent) !important",
    },
    ".cm-selectionMatch": { backgroundColor: "color-mix(in srgb, var(--search-match) 22%, transparent)" },
    ".cm-searchMatch": { backgroundColor: "color-mix(in srgb, var(--search-match) 35%, transparent)" },
    ".cm-searchMatch-selected": { backgroundColor: "color-mix(in srgb, var(--color-accent) 45%, transparent)" },
    ".cm-panels": { backgroundColor: "var(--color-bg-secondary)", color: "var(--color-text-primary)", borderColor: "var(--color-border)" },
    ".cm-panels input, .cm-panels button": { fontSize: "11px" },
    ".cm-textfield": { backgroundColor: "var(--color-bg-primary)", border: "1px solid var(--color-border)", color: "var(--color-text-primary)" },
    ".cm-button": { backgroundImage: "none", backgroundColor: "var(--color-bg-tertiary)", border: "1px solid var(--color-border)", color: "var(--color-text-primary)" },
    ".cm-foldPlaceholder": { backgroundColor: "var(--color-bg-tertiary)", border: "none", color: "var(--color-text-muted)" },
    ".cm-tooltip": { backgroundColor: "var(--color-bg-secondary)", border: "1px solid var(--color-border)" },
    ".cm-matchingBracket": { backgroundColor: "color-mix(in srgb, var(--color-accent) 25%, transparent)", outline: "none" },
  });

  function makeState(content: string): EditorState {
    return EditorState.create({
      doc: content,
      extensions: [
        basicSetup,
        keymap.of([indentWithTab]),
        Prec.highest(keymap.of([{ key: "Mod-s", preventDefault: true, run: () => (void save(), true) }])),
        syntaxHighlighting(classHighlighter),
        theme,
        language.of([]),
        // Keep the file's line endings when saving.
        EditorState.lineSeparator.of(content.includes("\r\n") ? "\r\n" : "\n"),
        EditorView.updateListener.of((u) => {
          if (u.docChanged) dirty = !!saved && !u.state.doc.eq(saved);
        }),
      ],
    });
  }

  async function loadLanguage() {
    const desc = LanguageDescription.matchFilename(languages, path);
    if (!desc || !view) return;
    try {
      const support = await desc.load();
      view?.dispatch({ effects: language.reconfigure(support) });
    } catch {
      // Plain text then.
    }
  }

  /** Show `content` as the saved file; `edited` (a draft) as the text being edited. */
  function show(content: string, edited: string | null = null) {
    const state = makeState(content);
    saved = state.doc;
    if (!view) {
      view = new EditorView({ state, parent: host! });
      void loadLanguage();
    } else {
      view.setState(state);
      void loadLanguage();
    }
    if (edited !== null && edited !== content) {
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: edited } });
    }
    dirty = !view.state.doc.eq(saved);
  }

  async function load() {
    error = null;
    try {
      const f = await readWorkFile(repoPath, path);
      file = f;
      stamp = f.stamp;
      diskChanged = false;
      if (f.content === null) return;
      await Promise.resolve();
      const draft = editorDrafts.get(repoPath, path);
      editorDrafts.delete(repoPath, path);
      if (draft && draft.content !== f.content) {
        restored = true;
        // Edited on top of a file that has changed since: say so.
        diskChanged = draft.stamp !== f.stamp;
        if (diskChanged) stamp = draft.stamp;
        show(f.content, draft.content);
      } else {
        show(f.content);
      }
    } catch (e) {
      error = String(e).includes("bad-path") ? i18n.t.editorBadPath : String(e);
    }
  }

  async function save(force = false) {
    if (!view || saving) return;
    if (!dirty && file?.exists) return;
    saving = true;
    // With the file's own line endings.
    const content = view.state.sliceDoc();
    try {
      stamp = await writeWorkFile(repoPath, path, content, force ? null : stamp);
      saved = view.state.doc;
      dirty = false;
      diskChanged = false;
      restored = false;
      if (file) file = { ...file, exists: true, content };
      toastStore.success(i18n.t.editorSaved(path));
      await refreshRepo();
    } catch (e) {
      if (String(e).includes("changed-on-disk")) diskChanged = true;
      else toastStore.error(String(e));
    } finally {
      saving = false;
    }
  }

  /** Throw away the edits and read the file again. */
  async function revert() {
    restored = false;
    await load();
    view?.focus();
  }

  /** The file may have changed outside (status refreshes on every change). */
  async function checkDisk() {
    if (!file || saving) return;
    try {
      const f = await readWorkFile(repoPath, path);
      if (f.stamp === stamp) return;
      if (!dirty && f.content !== null) {
        file = f;
        stamp = f.stamp;
        const sel = view?.state.selection.main.head ?? 0;
        show(f.content);
        view?.dispatch({ selection: { anchor: Math.min(sel, view.state.doc.length) } });
      } else if (dirty) {
        diskChanged = true;
      }
    } catch {
      // Gone or unreadable: the next save says so.
    }
  }

  $effect(() => {
    void repoStore.activeRepo?.status;
    untrack(() => void checkDisk());
  });

  onMount(() => {
    void load();
  });

  onDestroy(() => {
    // Leaving with unsaved edits keeps them for the next visit.
    if (view && dirty) editorDrafts.set(repoPath, path, { content: view.state.sliceDoc(), stamp });
    view?.destroy();
  });

  let name = $derived(path.split("/").pop() ?? path);
  let folder = $derived(path.includes("/") ? path.slice(0, path.lastIndexOf("/") + 1) : "");
</script>

<div data-file-editor={path} class="flex h-full min-h-0 flex-col">
  <div class="flex items-center gap-2 border-b border-border px-3 py-1.5">
    <div class="flex min-w-0 flex-1 items-center gap-1 text-xs" title={path}>
      <span class="truncate text-text-muted">{folder}</span>
      <span class="shrink-0 font-medium text-text-primary">{name}</span>
      {#if dirty}
        <span data-editor-dirty class="ml-1 h-2 w-2 shrink-0 rounded-full bg-accent" title={i18n.t.editorUnsaved}></span>
      {/if}
      {#if file && !file.exists}
        <span class="ml-1 shrink-0 rounded bg-diff-add-bg px-1 text-[10px] text-diff-add">{i18n.t.editorNewFile}</span>
      {/if}
    </div>
    {#if file?.exists}
      <button
        onclick={() => openWorkingDiff(path)}
        title={i18n.t.editorChanges}
        class="flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-text-secondary hover:bg-bg-hover hover:text-text-primary"
      ><GitCompareArrows size={12} />{i18n.t.editorChanges}</button>
    {/if}
    <button
      onclick={revert}
      disabled={!dirty || saving}
      data-editor-revert
      title={i18n.t.editorRevertHint}
      class="flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-text-secondary hover:bg-bg-hover hover:text-text-primary disabled:opacity-40"
    ><Undo2 size={12} />{i18n.t.editorRevert}</button>
    <button
      onclick={() => save()}
      disabled={(!dirty && !!file?.exists) || saving || !file || file.content === null}
      data-editor-save
      class="flex items-center gap-1 rounded bg-accent px-2 py-0.5 text-[11px] font-medium text-white hover:bg-accent-hover disabled:opacity-40"
    >
      {#if saving}<Loader2 size={12} class="animate-spin" />{:else}<Save size={12} />{/if}
      {i18n.t.editorSave}
    </button>
  </div>

  {#if diskChanged}
    <div data-editor-disk-changed class="flex flex-wrap items-center gap-2 border-b border-border bg-yellow-500/10 px-3 py-1.5 text-[11px] text-yellow-300">
      <TriangleAlert size={12} class="shrink-0" />
      <span class="min-w-0 flex-1">{i18n.t.editorDiskChanged}</span>
      <button onclick={revert} class="rounded px-1.5 py-0.5 hover:bg-yellow-500/20">{i18n.t.editorReload}</button>
      <button onclick={() => save(true)} data-editor-overwrite class="rounded px-1.5 py-0.5 hover:bg-yellow-500/20">{i18n.t.editorOverwrite}</button>
    </div>
  {:else if restored && dirty}
    <div data-editor-restored class="border-b border-border bg-bg-tertiary px-3 py-1 text-[11px] text-text-secondary">{i18n.t.editorRestored}</div>
  {/if}

  {#if error}
    <p class="px-3 py-4 text-xs text-diff-remove">{error}</p>
  {:else if file && file.content === null}
    <div data-editor-unsupported class="flex flex-col items-center gap-3 px-6 py-10 text-center text-xs text-text-secondary">
      <p>{file.too_large ? i18n.t.editorTooLarge(Math.round(file.size / 1024 / 1024)) : i18n.t.editorBinary}</p>
      <button onclick={() => openFileInEditor(path)} class="flex items-center gap-1 rounded border border-border px-3 py-1 hover:bg-bg-hover">
        <SquareArrowOutUpRight size={12} />{i18n.t.openInEditor}
      </button>
    </div>
  {/if}
  <div bind:this={host} class="min-h-0 flex-1 overflow-hidden" class:hidden={!!error || file?.content === null}></div>
</div>
