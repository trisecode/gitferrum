import type { FlowConfig, FlowKind } from "$lib/types";

export const FLOW_KINDS: FlowKind[] = ["feature", "release", "hotfix"];

/** The kind of a Git Flow branch and its name without the prefix, or null. */
export function flowKindOf(config: FlowConfig, branch: string): { kind: FlowKind; name: string } | null {
  for (const kind of FLOW_KINDS) {
    const prefix = config[kind];
    if (prefix && branch.startsWith(prefix) && branch.length > prefix.length) {
      return { kind, name: branch.slice(prefix.length) };
    }
  }
  return null;
}

/** The branch a kind starts from. */
export function flowBase(config: FlowConfig, kind: FlowKind): string {
  return kind === "hotfix" ? config.main : config.develop;
}

/** Where finishing a branch of `kind` merges it, in order. */
export function flowTargets(config: FlowConfig, kind: FlowKind): string[] {
  return kind === "feature" ? [config.develop] : [config.main, config.develop];
}

/** In-progress Git Flow branches among `branches`, by kind. */
export function flowBranches(config: FlowConfig, branches: string[]): Record<FlowKind, string[]> {
  const out: Record<FlowKind, string[]> = { feature: [], release: [], hotfix: [] };
  for (const b of branches) {
    const k = flowKindOf(config, b);
    if (k) out[k.kind].push(b);
  }
  for (const kind of FLOW_KINDS) out[kind].sort();
  return out;
}
