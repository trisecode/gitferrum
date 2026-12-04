<script lang="ts">
  import { repoStore } from "$lib/stores/repo.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { lfsActionWithToast } from "$lib/services/repo-tools";
  import { HardDrive, X, AlertTriangle } from "lucide-svelte";

  let lfs = $derived(repoStore.activeRepo?.lfs ?? null);
  let missing = $derived(lfs?.files.filter((f) => !f.downloaded).length ?? 0);
</script>

{#if lfs}
  <div data-lfs class="space-y-1 px-4 py-1 text-xs">
    {#if !lfs.installed}
      <p class="flex items-center gap-1.5 text-yellow-400">
        <AlertTriangle size={12} />
        {i18n.t.lfsNotInstalled}
      </p>
    {/if}
    {#each lfs.patterns as pattern (pattern)}
      <div class="group/lfs flex items-center gap-2 text-text-primary">
        <HardDrive size={12} class="shrink-0 text-text-muted" />
        <span class="min-w-0 flex-1 truncate font-mono">{pattern}</span>
        {#if lfs.installed}
          <button
            onclick={() => lfsActionWithToast("untrack", pattern)}
            title={i18n.t.lfsUntrack}
            aria-label={i18n.t.lfsUntrack}
            class="hidden rounded p-0.5 text-text-muted hover:text-diff-remove group-hover/lfs:block"
          >
            <X size={11} />
          </button>
        {/if}
      </div>
    {/each}
    {#if lfs.installed}
      <p class="text-text-muted">
        {i18n.t.lfsFiles(lfs.files.length)}{#if missing > 0} · <span class="text-yellow-400">{i18n.t.lfsNotDownloaded(missing)}</span>{/if}
      </p>
    {/if}
  </div>
{/if}
