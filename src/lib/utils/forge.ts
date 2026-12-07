import type { CheckState, CommitNode, ForgeKind, Issue, PullRequest } from "$lib/types";

export function forgeName(kind: ForgeKind): string {
  return { github: "GitHub", gitlab: "GitLab", bitbucket: "Bitbucket", azure: "Azure DevOps" }[kind];
}

/** Lower case, ASCII, words joined by "-", at most `max` characters. */
export function slugify(text: string, max = 40): string {
  const slug = text
    .normalize("NFKD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  if (slug.length <= max) return slug;
  // Cut at a word boundary when there is one.
  const cut = slug.slice(0, max);
  const dash = cut.lastIndexOf("-");
  return (dash > max / 2 ? cut.slice(0, dash) : cut).replace(/-+$/, "");
}

/** `123-fix-login-on-safari` (or `issue-123` for a title with no letters). */
export function issueBranchName(issue: Pick<Issue, "number" | "title">): string {
  const slug = slugify(issue.title);
  return slug ? `${issue.number}-${slug}` : `issue-${issue.number}`;
}

/**
 * Commits worth asking CI about: pull request heads, then branch tips in
 * graph order (newest first), without repeats, at most `max`.
 */
export function ciTargets(nodes: CommitNode[], prs: PullRequest[] | null, head: string | null, max = 30): string[] {
  const out: string[] = [];
  const add = (oid: string | null | undefined) => {
    if (oid && !out.includes(oid) && out.length < max) out.push(oid);
  };
  add(head);
  for (const pr of prs ?? []) add(pr.head_sha);
  for (const n of nodes) {
    if (out.length >= max) break;
    if (n.refs.some((r) => r.kind !== "tag")) add(n.oid);
  }
  return out;
}

/** Colour class per CI state. */
export function ciColor(state: CheckState): string {
  return state === "success"
    ? "text-diff-add"
    : state === "failure"
      ? "text-diff-remove"
      : state === "pending"
        ? "text-yellow-400"
        : "text-text-muted";
}
