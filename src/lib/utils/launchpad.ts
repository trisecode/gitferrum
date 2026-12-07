import type { Issue, PullRequest } from "$lib/types";

/** A pull request or issue with the repository it belongs to. */
export interface Item<T> {
  repo: string;
  /** Repository name shown next to it. */
  label: string;
  /** The signed-in user on its service, if known. */
  viewer: string | null;
  item: T;
}

const same = (a: string, b: string | null) => !!b && a.toLowerCase() === b.toLowerCase();

const newest = <T extends { updated_at: string }>(a: Item<T>, b: Item<T>) =>
  Date.parse(b.item.updated_at || "0") - Date.parse(a.item.updated_at || "0");

/** Pull requests waiting on you first, then your own, then the rest; newest first in each. */
export function groupPullRequests(items: Item<PullRequest>[]): { review: Item<PullRequest>[]; mine: Item<PullRequest>[]; others: Item<PullRequest>[] } {
  const review: Item<PullRequest>[] = [];
  const mine: Item<PullRequest>[] = [];
  const others: Item<PullRequest>[] = [];
  for (const i of items) {
    if (same(i.item.author, i.viewer)) mine.push(i);
    else if ((i.item.reviewers ?? []).some((r) => same(r, i.viewer))) review.push(i);
    else others.push(i);
  }
  return { review: review.sort(newest), mine: mine.sort(newest), others: others.sort(newest) };
}

/** Issues assigned to you first; newest first in each. */
export function groupIssues(items: Item<Issue>[]): { assigned: Item<Issue>[]; others: Item<Issue>[] } {
  const assigned = items.filter((i) => i.item.assignees.some((a) => same(a, i.viewer)));
  const others = items.filter((i) => !assigned.includes(i));
  return { assigned: assigned.sort(newest), others: others.sort(newest) };
}

/** The folder name of a path. */
export function repoName(path: string): string {
  return path.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || path;
}
