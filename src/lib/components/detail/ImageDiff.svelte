<script lang="ts">
  import type { FileDiff } from "$lib/types";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { readFileBytes } from "$lib/services/git";
  import { errorMessage } from "$lib/services/network";
  import { imageSides, imageType, type DiffSource, type FileVersion } from "$lib/utils/diff-view";

  let { file, source }: { file: FileDiff; source: DiffSource } = $props();

  type Side = { url: string; bytes: number; width: number; height: number } | null;
  type Mode = "side" | "swipe" | "onion";

  let before = $state<Side>(null);
  let after = $state<Side>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let mode = $state<Mode>("side");
  /** Swipe position / onion-skin opacity, 0–100. */
  let amount = $state(50);

  const mime = $derived(imageType(file.path) ?? "application/octet-stream");

  async function load(v: FileVersion | null): Promise<Side> {
    const repo = repoStore.activeRepo;
    if (!v || !repo) return null;
    const b64 = await readFileBytes(repo.repoPath, v.rev, v.path);
    if (b64 === null) return null;
    const url = `data:${mime};base64,${b64}`;
    const { width, height } = await new Promise<{ width: number; height: number }>((resolve) => {
      const img = new Image();
      img.onload = () => resolve({ width: img.naturalWidth, height: img.naturalHeight });
      img.onerror = () => resolve({ width: 0, height: 0 });
      img.src = url;
    });
    return { url, bytes: Math.floor((b64.length * 3) / 4), width, height };
  }

  $effect(() => {
    const sides = imageSides(file, source);
    let stale = false;
    loading = true;
    error = null;
    Promise.all([load(sides.before), load(sides.after)])
      .then(([b, a]) => {
        if (stale) return;
        before = b;
        after = a;
      })
      .catch((e) => !stale && (error = errorMessage(e).includes("file-too-large") ? i18n.t.imageTooLarge : errorMessage(e)))
      .finally(() => !stale && (loading = false));
    return () => {
      stale = true;
    };
  });

  function size(n: number): string {
    return n < 1024 ? `${n} B` : n < 1024 * 1024 ? `${(n / 1024).toFixed(1)} KB` : `${(n / 1024 / 1024).toFixed(1)} MB`;
  }

  let both = $derived(!!before && !!after);
  const modes: { id: Mode; label: () => string }[] = [
    { id: "side", label: () => i18n.t.imageSideBySide },
    { id: "swipe", label: () => i18n.t.imageSwipe },
    { id: "onion", label: () => i18n.t.imageOnionSkin },
  ];
</script>

{#snippet meta(side: Side, label: string, tint: string)}
  <div class="mb-1 flex items-center gap-2 text-[10px]">
    <span class="font-semibold uppercase tracking-wider {tint}">{label}</span>
    {#if side}<span class="text-text-muted">{side.width}×{side.height} · {size(side.bytes)}</span>{/if}
  </div>
{/snippet}

<div data-image-diff class="mb-4 overflow-hidden rounded border border-border">
  <div class="flex items-center gap-2 bg-bg-tertiary px-3 py-1 text-xs">
    <span class="min-w-0 flex-1 truncate font-medium text-text-secondary">
      {#if file.old_path}<span class="text-text-muted">{file.old_path} → </span>{/if}{file.path}
    </span>
    {#if both}
      <div class="flex overflow-hidden rounded border border-border text-[11px]">
        {#each modes as m, i}
          <button
            onclick={() => (mode = m.id)}
            class="px-2 py-0.5 transition-colors hover:bg-bg-hover {i > 0 ? 'border-l border-border' : ''}"
            class:bg-bg-primary={mode === m.id}
            class:text-text-primary={mode === m.id}
            class:text-text-muted={mode !== m.id}
          >{m.label()}</button>
        {/each}
      </div>
    {/if}
  </div>

  <div class="p-3">
    {#if loading}
      <div class="py-6 text-center text-xs text-text-muted">{i18n.t.loading}</div>
    {:else if error}
      <div class="text-xs text-diff-remove">{error}</div>
    {:else if both && mode !== "side"}
      {@const b = before!}
      {@const a = after!}
      <div class="mb-1 flex justify-between text-[10px]">
        <span class="font-semibold uppercase tracking-wider text-diff-remove">{i18n.t.imageBefore}</span>
        <span class="font-semibold uppercase tracking-wider text-diff-add">{i18n.t.imageAfter}</span>
      </div>
      <div class="checker relative mx-auto w-fit max-w-full">
        <img src={b.url} alt={i18n.t.imageBefore} class="block max-h-[60vh] max-w-full" />
        <img
          src={a.url}
          alt={i18n.t.imageAfter}
          class="absolute left-0 top-0 h-full w-full object-contain object-left-top"
          style={mode === "swipe" ? `clip-path: inset(0 0 0 ${amount}%)` : `opacity: ${amount / 100}`}
        />
        {#if mode === "swipe"}
          <div class="pointer-events-none absolute bottom-0 top-0 w-px bg-accent" style="left: {amount}%"></div>
        {/if}
      </div>
      <input type="range" min="0" max="100" bind:value={amount} aria-label={modes.find((m) => m.id === mode)?.label()} class="mt-2 w-full accent-accent" />
    {:else}
      <div class="grid gap-3 {both ? 'grid-cols-2' : 'grid-cols-1'}">
        {#if before}
          <div data-image-side="before">
            {@render meta(before, i18n.t.imageBefore, "text-diff-remove")}
            <div class="checker rounded border border-diff-remove/40 p-1"><img src={before.url} alt={i18n.t.imageBefore} class="mx-auto block max-h-[50vh] max-w-full" /></div>
          </div>
        {/if}
        {#if after}
          <div data-image-side="after">
            {@render meta(after, i18n.t.imageAfter, "text-diff-add")}
            <div class="checker rounded border border-diff-add/40 p-1"><img src={after.url} alt={i18n.t.imageAfter} class="mx-auto block max-h-[50vh] max-w-full" /></div>
          </div>
        {/if}
        {#if !before && !after}
          <div class="text-xs text-text-muted">{i18n.t.binary}</div>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  /* Transparent pixels show as a checkerboard. */
  .checker {
    background-color: #fff;
    background-image:
      linear-gradient(45deg, #d4d4d8 25%, transparent 25%),
      linear-gradient(-45deg, #d4d4d8 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, #d4d4d8 75%),
      linear-gradient(-45deg, transparent 75%, #d4d4d8 75%);
    background-size: 16px 16px;
    background-position: 0 0, 0 8px, 8px -8px, -8px 0;
  }
</style>
