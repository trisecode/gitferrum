import { describe, it, expect, vi } from "vitest";

vi.mock("$lib/services/git", () => ({}));
vi.mock("$lib/services/repo-actions", () => ({}));

const { dropOptions, remoteOf } = await import("$lib/services/branch-drop");

describe("branch drop", () => {
  it("offers merge, rebase and fast-forward between local branches", () => {
    expect(dropOptions({ name: "feat", kind: "localbranch" }, { name: "main", kind: "localbranch" })).toEqual([
      { action: "merge", branch: "main", other: "feat" },
      { action: "rebase", branch: "feat", other: "main" },
      { action: "fast-forward", branch: "main", other: "feat" },
    ]);
  });

  it("does not rebase a remote branch onto a local one", () => {
    const actions = dropOptions({ name: "origin/main", kind: "remotebranch" }, { name: "main", kind: "localbranch" }).map((o) => o.action);
    expect(actions).toEqual(["merge", "fast-forward"]);
  });

  it("pushes or rebases a local branch dropped on a remote branch", () => {
    expect(dropOptions({ name: "feat", kind: "localbranch" }, { name: "origin/feat/x", kind: "remotebranch" })).toEqual([
      { action: "push", branch: "feat", other: "origin" },
      { action: "rebase", branch: "feat", other: "origin/feat/x" },
    ]);
    expect(dropOptions({ name: "up/a", kind: "remotebranch" }, { name: "origin/a", kind: "remotebranch" })).toEqual([]);
  });

  it("ignores tags and dropping a branch on itself", () => {
    expect(dropOptions({ name: "v1", kind: "tag" }, { name: "main", kind: "localbranch" })).toEqual([]);
    expect(dropOptions({ name: "main", kind: "localbranch" }, { name: "main", kind: "localbranch" })).toEqual([]);
  });

  it("reads the remote of a remote branch", () => {
    expect(remoteOf("origin/feat/x")).toBe("origin");
  });
});
