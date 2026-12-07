import type { TrackerAccount, TrackerIssue, TrackerKind } from "$lib/types";
import { slugify } from "./forge";

export function trackerName(kind: TrackerKind): string {
  return kind === "jira" ? "Jira" : kind === "linear" ? "Linear" : "Azure DevOps";
}

/** "Jira · acme.atlassian.net", "Linear", "Azure DevOps · acme". */
export function accountLabel(a: TrackerAccount): string {
  return a.site ? `${trackerName(a.kind)} · ${a.site}` : trackerName(a.kind);
}

/**
 * The tracker's own suggestion (Linear), else `web-7-login-fails` from the
 * key and title; with a prefix (Git Flow's "feature/") in front of ours.
 */
export function trackerBranchName(issue: Pick<TrackerIssue, "kind" | "key" | "title" | "branch_name">, prefix = ""): string {
  if (issue.branch_name) return issue.branch_name;
  const key = slugify(issue.key, 20);
  const slug = slugify(issue.title);
  return prefix + (slug ? `${key}-${slug}` : key);
}

export type TrackerErrorCode = "auth" | "not-connected" | "bad-site" | "bad-email";

export function trackerErrorCode(e: unknown): TrackerErrorCode | null {
  const m = /^(?:Error: )?tracker-(auth|not-connected|bad-site|bad-email)$/.exec(String(e));
  return m ? (m[1] as TrackerErrorCode) : null;
}
