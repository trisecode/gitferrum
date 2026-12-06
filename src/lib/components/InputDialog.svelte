<script lang="ts">
  import { i18n } from "$lib/stores/i18n.svelte";
  import { X } from "lucide-svelte";
  import { untrack } from "svelte";

  type Field = { id: string; label: string; value?: string; placeholder?: string; hint?: string; required?: boolean; mono?: boolean };

  let {
    title,
    fields,
    submitLabel,
    onsubmit,
    oncancel,
  }: {
    title: string;
    fields: Field[];
    submitLabel: string;
    /** Resolves true when done (closes), false to stay open. */
    onsubmit: (values: Record<string, string>) => Promise<boolean>;
    oncancel: () => void;
  } = $props();

  // Fields are fixed for the dialog's lifetime.
  let values = $state<Record<string, string>>(untrack(() => Object.fromEntries(fields.map((f) => [f.id, f.value ?? ""]))));
  let busy = $state(false);
  let valid = $derived(fields.every((f) => !f.required || values[f.id]?.trim()));

  async function submit() {
    if (!valid || busy) return;
    busy = true;
    try {
      const trimmed = Object.fromEntries(Object.entries(values).map(([k, v]) => [k, v.trim()]));
      if (await onsubmit(trimmed)) oncancel();
    } finally {
      busy = false;
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" onkeydown={(e) => e.key === "Escape" && oncancel()}>
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    role="dialog"
    aria-label={title}
    tabindex="-1"
    class="flex w-[440px] flex-col rounded-lg border border-border bg-bg-secondary shadow-2xl"
    onclick={(e) => e.stopPropagation()}
  >
    <div class="flex items-center justify-between border-b border-border px-4 py-2">
      <span class="text-sm font-semibold text-text-primary">{title}</span>
      <button onclick={oncancel} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary"><X size={14} /></button>
    </div>
    <div class="space-y-3 p-4">
      {#each fields as f, i (f.id)}
        <div>
          <label for="input-{f.id}" class="mb-1 block text-xs font-medium text-text-secondary">{f.label}</label>
          <!-- svelte-ignore a11y_autofocus -->
          <input
            id="input-{f.id}"
            bind:value={values[f.id]}
            onkeydown={(e) => e.key === "Enter" && submit()}
            placeholder={f.placeholder}
            autofocus={i === 0}
            class="w-full rounded border border-border bg-bg-primary px-3 py-2 text-sm text-text-primary placeholder:text-text-muted focus:border-accent focus:outline-none"
            class:font-mono={f.mono}
          />
          {#if f.hint}<p class="mt-1 text-[11px] text-text-muted">{f.hint}</p>{/if}
        </div>
      {/each}
    </div>
    <div class="flex items-center justify-end gap-2 border-t border-border px-4 py-2">
      <button onclick={oncancel} class="rounded px-3 py-1.5 text-sm text-text-secondary hover:bg-bg-hover">{i18n.t.cancel}</button>
      <button
        onclick={submit}
        disabled={!valid || busy}
        class="rounded bg-accent px-3 py-1.5 text-sm font-medium text-white hover:bg-accent-hover disabled:opacity-50"
      >
        {submitLabel}
      </button>
    </div>
  </div>
</div>
