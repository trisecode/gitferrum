<script lang="ts" module>
  import type { Author } from "$lib/types";

  /** Authors by repository, loaded once per session (refreshed on open). */
  const cache = new Map<string, Author[]>();
</script>

<script lang="ts">
  import { tick } from "svelte";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { identityStore } from "$lib/stores/identity.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { repoAuthors } from "$lib/services/git";
  import { matchAuthors, parseCoAuthor, type CoAuthor } from "$lib/utils/coauthors";
  import { Users } from "lucide-svelte";

  /** Pick co-authors from the repository's authors, or type `Name <email>`. */
  let { value = $bindable([]) }: { value: CoAuthor[] } = $props();

  let open = $state(false);
  let query = $state("");
  let authors = $state<Author[]>([]);
  let active = $state(0);
  let input = $state<HTMLInputElement | null>(null);
  let root = $state<HTMLDivElement | null>(null);

  let exclude = $derived([...value.map((v) => v.email), ...(identityStore.identity?.email ? [identityStore.identity.email] : [])]);
  let parsed = $derived(parseCoAuthor(query));
  /** A `Name <email>` typed by hand that is not in the list. */
  let typed = $derived.by(() => {
    const a = parsed;
    if (!a) return null;
    const same = (e: string) => e.toLowerCase() === a.email.toLowerCase();
    return exclude.some(same) || authors.some((x) => same(x.email)) ? null : a;
  });
  let options = $derived<CoAuthor[]>(typed ? [typed] : matchAuthors(authors, parsed ? parsed.email : query, exclude));

  $effect(() => {
    void options.length;
    active = 0;
  });

  async function toggle() {
    open = !open;
    if (!open) return;
    query = "";
    const path = repoStore.activeRepo?.repoPath;
    if (path) {
      authors = cache.get(path) ?? [];
      repoAuthors(path)
        .then((list) => {
          cache.set(path, list);
          if (repoStore.activeRepo?.repoPath === path) authors = list;
        })
        .catch(() => {});
    }
    await tick();
    input?.focus();
  }

  function pick(a: CoAuthor) {
    value = [...value, { name: a.name, email: a.email }];
    query = "";
    input?.focus();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      active = Math.min(active + 1, options.length - 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      active = Math.max(active - 1, 0);
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (options[active]) pick(options[active]);
    } else if (e.key === "Escape") {
      e.stopPropagation();
      open = false;
    }
  }

  function onWindowClick(e: MouseEvent) {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }
</script>

<svelte:window onclick={onWindowClick} />

<div class="relative" bind:this={root}>
  <button
    type="button"
    onclick={toggle}
    data-coauthors-open
    title={i18n.t.coAuthorsHint}
    class="flex items-center gap-1 whitespace-nowrap rounded px-1.5 py-0.5 text-[11px] text-text-secondary hover:bg-bg-hover hover:text-accent"
    class:text-accent={value.length > 0}
  >
    <Users size={11} />
    {value.length > 0 ? i18n.t.coAuthorsN(value.length) : i18n.t.coAuthors}
  </button>

  {#if open}
    <div data-coauthors-popover class="absolute bottom-full left-0 z-40 mb-1 w-72 rounded-lg border border-border bg-bg-secondary p-1.5 shadow-xl">
      <input
        bind:this={input}
        bind:value={query}
        {onkeydown}
        data-coauthors-search
        aria-label={i18n.t.coAuthors}
        placeholder={i18n.t.coAuthorsSearch}
        class="mb-1 w-full rounded border border-border bg-bg-primary px-2 py-1 text-xs text-text-primary placeholder:text-text-muted focus:border-accent focus:outline-none"
      />
      <div role="listbox" aria-label={i18n.t.coAuthors} class="max-h-56 overflow-y-auto">
        {#each options as a, i (a.email)}
          <button
            type="button"
            role="option"
            aria-selected={i === active}
            data-coauthor-option={a.email}
            onclick={() => pick(a)}
            onmouseenter={() => (active = i)}
            class="flex w-full flex-col items-start rounded px-2 py-1 text-left text-xs"
            class:bg-bg-hover={i === active}
          >
            {#if a === typed}
              <span class="text-text-primary">{i18n.t.coAuthorsAdd(`${a.name} <${a.email}>`)}</span>
            {:else}
              <span class="text-text-primary">{a.name}</span>
              <span class="text-[10px] text-text-muted">{a.email}</span>
            {/if}
          </button>
        {:else}
          <p class="px-2 py-1.5 text-[11px] text-text-muted">{i18n.t.coAuthorsNone}</p>
        {/each}
      </div>
    </div>
  {/if}
</div>
