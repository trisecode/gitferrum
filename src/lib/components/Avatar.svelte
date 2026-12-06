<script lang="ts" module>
  // Shared by every avatar: each email is hashed, and each missing photo
  // asked for, once while the app runs.
  const urls = new Map<string, Promise<string | null>>();
  const missing = new Set<string>();
</script>

<script lang="ts">
  import { uiStore } from "$lib/stores/ui.svelte";
  import { initials, hueFor, photoUrl } from "$lib/utils/avatar";

  let { name, email, size = 16 }: { name: string; email: string; size?: number } = $props();

  let url = $state<string | null>(null);
  let loaded = $state(false);

  $effect(() => {
    url = null;
    loaded = false;
    if (!uiStore.showAvatars) return;
    // Twice the size for sharp pictures on Retina screens.
    const key = `${email.trim().toLowerCase()} ${size * 2}`;
    let p = urls.get(key);
    if (!p) urls.set(key, (p = photoUrl(email, size * 2)));
    let stale = false;
    p.then((u) => !stale && (url = u && !missing.has(u) ? u : null));
    return () => {
      stale = true;
    };
  });
</script>

<span
  data-avatar
  class="relative inline-flex shrink-0 select-none items-center justify-center overflow-hidden rounded-full font-semibold leading-none text-white"
  style="width: {size}px; height: {size}px; font-size: {Math.max(7, Math.round(size * 0.42))}px; background-color: hsl({hueFor(email || name)} 45% 42%);"
  title="{name} <{email}>"
  aria-hidden="true"
>
  {#if !loaded}{initials(name, email)}{/if}
  {#if url}
    <img
      src={url}
      alt=""
      class="absolute inset-0 h-full w-full object-cover"
      class:invisible={!loaded}
      onload={() => (loaded = true)}
      onerror={() => {
        if (url) missing.add(url);
        url = null;
      }}
      referrerpolicy="no-referrer"
      loading="lazy"
    />
  {/if}
</span>
