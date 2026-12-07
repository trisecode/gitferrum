import { describe, it, expect } from "vitest";
import { groupPullRequests, groupIssues, repoName } from "$lib/utils/launchpad";
import type { Issue, PullRequest } from "$lib/types";

function pr(number: number, author: string, reviewers: string[], updated_at: string): PullRequest {
  return { number, title: `PR ${number}`, html_url: "", draft: false, author, head_ref: "x", head_sha: null, head_repo: null, same_repo: true, base_ref: "main", updated_at, reviewers };
}
function issue(number: number, assignees: string[], updated_at = ""): Issue {
  return { number, title: "", html_url: "", author: "x", labels: [], assignees, updated_at };
}

describe("launchpad", () => {
  it("puts what waits on you first, then yours, then the rest, newest first", () => {
    const at = (item: PullRequest, viewer: string | null = "Ana") => ({ repo: "/r", label: "r", viewer, item });
    const g = groupPullRequests([
      at(pr(1, "bo", ["ana"], "2026-01-01T00:00:00Z")),
      at(pr(2, "ana", ["bo"], "2026-01-01T00:00:00Z")),
      at(pr(3, "bo", [], "2026-01-01T00:00:00Z")),
      at(pr(4, "cy", ["ANA"], "2026-02-01T00:00:00Z")),
      // Viewer unknown on that service: nothing is "yours".
      at(pr(5, "ana", ["ana"], "2026-01-01T00:00:00Z"), null),
    ]);
    expect(g.review.map((i) => i.item.number)).toEqual([4, 1]);
    expect(g.mine.map((i) => i.item.number)).toEqual([2]);
    expect(g.others.map((i) => i.item.number)).toEqual([3, 5]);
  });

  it("puts issues assigned to you first", () => {
    const g = groupIssues([
      { repo: "/r", label: "r", viewer: "ana", item: issue(1, ["bo"]) },
      { repo: "/r", label: "r", viewer: "ana", item: issue(2, ["bo", "ana"]) },
    ]);
    expect(g.assigned.map((i) => i.item.number)).toEqual([2]);
    expect(g.others.map((i) => i.item.number)).toEqual([1]);
  });

  it("names a repository by its folder", () => {
    expect(repoName("/home/me/code/app/")).toBe("app");
    expect(repoName("C:\\code\\api")).toBe("api");
  });
});
