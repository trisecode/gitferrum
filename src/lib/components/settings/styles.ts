/** Shared look of the Settings sections. */
export const input =
  "w-full rounded-md border border-border bg-bg-primary px-2.5 py-1.5 text-xs text-text-primary placeholder:text-text-muted focus:border-accent focus:outline-none disabled:opacity-50";
export const primaryButton =
  "inline-flex shrink-0 items-center justify-center gap-1.5 rounded-md bg-accent px-3 py-1.5 text-xs font-medium text-white transition-colors hover:bg-accent-hover disabled:opacity-40";
export const secondaryButton =
  "inline-flex shrink-0 items-center justify-center gap-1.5 rounded-md border border-border bg-bg-primary px-2.5 py-1.5 text-xs text-text-primary transition-colors hover:bg-bg-hover disabled:opacity-40";
export const segment = (active: boolean) =>
  `rounded-md border px-2 py-1.5 text-xs transition-colors ${
    active ? "border-accent bg-accent/15 text-accent" : "border-border bg-bg-primary text-text-primary hover:bg-bg-hover"
  }`;
