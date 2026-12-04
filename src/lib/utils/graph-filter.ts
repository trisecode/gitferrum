import type { GraphFilter, RefLabel } from "$lib/types";

export const EMPTY_FILTER: GraphFilter = {
  hidden: [],
  solo: [],
  author: null,
  mine: false,
  since: null,
  until: null,
};

/** The full ref name the backend filters on, e.g. `refs/heads/main`. */
export function fullRefName(ref: Pick<RefLabel, "name" | "kind">): string {
  switch (ref.kind) {
    case "localbranch":
      return `refs/heads/${ref.name}`;
    case "remotebranch":
      return `refs/remotes/${ref.name}`;
    case "tag":
      return `refs/tags/${ref.name}`;
  }
}

/** Whether the filter changes what the graph shows at all. */
export function isFiltered(f: GraphFilter): boolean {
  return (
    f.hidden.length > 0 ||
    f.solo.length > 0 ||
    !!f.author?.trim() ||
    f.mine ||
    f.since !== null ||
    f.until !== null
  );
}

/** Hide a ref, or show it again. Hiding drops it from solo too. */
export function toggleHidden(f: GraphFilter, ref: string): GraphFilter {
  const hidden = f.hidden.includes(ref) ? f.hidden.filter((r) => r !== ref) : [...f.hidden, ref];
  return { ...f, hidden, solo: f.solo.filter((r) => r !== ref) };
}

/** Add a ref to solo, or take it out. Soloing un-hides it. */
export function toggleSolo(f: GraphFilter, ref: string): GraphFilter {
  const solo = f.solo.includes(ref) ? f.solo.filter((r) => r !== ref) : [...f.solo, ref];
  return { ...f, solo, hidden: f.hidden.filter((r) => r !== ref) };
}

/** Keep only filter entries for refs that still exist. */
export function pruneFilter(f: GraphFilter, existing: Set<string>): GraphFilter {
  const keep = (list: string[]) => list.filter((r) => existing.has(r));
  const hidden = keep(f.hidden);
  const solo = keep(f.solo);
  if (hidden.length === f.hidden.length && solo.length === f.solo.length) return f;
  return { ...f, hidden, solo };
}

const KEY = "gitferrum-graph-filter:";

export function loadFilter(repoPath: string): GraphFilter {
  try {
    const raw = localStorage.getItem(KEY + repoPath);
    if (!raw) return { ...EMPTY_FILTER };
    const data = JSON.parse(raw);
    const list = (v: unknown) => (Array.isArray(v) ? v.filter((x) => typeof x === "string") : []);
    const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : null);
    return {
      hidden: list(data.hidden),
      solo: list(data.solo),
      author: typeof data.author === "string" ? data.author : null,
      mine: data.mine === true,
      since: num(data.since),
      until: num(data.until),
    };
  } catch {
    return { ...EMPTY_FILTER };
  }
}

export function saveFilter(repoPath: string, f: GraphFilter): void {
  if (isFiltered(f)) localStorage.setItem(KEY + repoPath, JSON.stringify(f));
  else localStorage.removeItem(KEY + repoPath);
}
