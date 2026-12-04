import { describe, it, expect } from "vitest";
import { forgeName, slugify, issueBranchName, ciTargets, ciColor } from "$lib/utils/forge";
import type { CommitNode, PullRequest, RefKind } from "$lib/types";

function node(oid: string, refs: [string, RefKind][] = []): CommitNode {
  return {
    oid,
    short_oid: oid.slice(0, 7),
    message: "",
    body: "",
    author_name: "",
    author_email: "",
    author_timestamp: 0,
    parents: [],
    refs: refs.map(([name, kind]) => ({ name, kind, is_head: false })),
    column: 0,
    row: 0,
    color_index: 0,
    dimmed: false,
    signed: false,
  };
}

const pr = (number: number, head_sha: string | null) => ({ number, head_sha }) as PullRequest;

describe("forgeName", () => {
  it("names each service", () => {
    expect(forgeName("github")).toBe("GitHub");
    expect(forgeName("gitlab")).toBe("GitLab");
    expect(forgeName("bitbucket")).toBe("Bitbucket");
  });
});

describe("slugify", () => {
  it("lower-cases and joins words with dashes", () => {
    expect(slugify("Fix Login on Safari!")).toBe("fix-login-on-safari");
  });
  it("strips accents", () => {
    expect(slugify("Añadir canción élite")).toBe("anadir-cancion-elite");
  });
  it("trims leading and trailing separators", () => {
    expect(slugify("  --[WIP] crash--  ")).toBe("wip-crash");
  });
  it("cuts long titles at a word boundary", () => {
    const s = slugify("the quick brown fox jumps over the lazy dog again", 20);
    expect(s.length).toBeLessThanOrEqual(20);
    expect(s).toBe("the-quick-brown-fox");
  });
  it("cuts a single long word hard", () => {
    expect(slugify("a".repeat(50), 10)).toBe("a".repeat(10));
  });
});

describe("issueBranchName", () => {
  it("prefixes the issue number", () => {
    expect(issueBranchName({ number: 123, title: "Fix login" })).toBe("123-fix-login");
  });
  it("falls back when the title has no letters", () => {
    expect(issueBranchName({ number: 7, title: "🚀!!" })).toBe("issue-7");
  });
});

describe("ciTargets", () => {
  const nodes = [node("c1"), node("c2", [["main", "localbranch"]]), node("c3", [["v1", "tag"]]), node("c4", [["origin/x", "remotebranch"]])];

  it("puts HEAD, then PR heads, then branch tips, skipping tags", () => {
    expect(ciTargets(nodes, [pr(1, "p1"), pr(2, null)], "c1")).toEqual(["c1", "p1", "c2", "c4"]);
  });
  it("does not repeat commits", () => {
    expect(ciTargets(nodes, [pr(1, "c2")], "c2")).toEqual(["c2", "c4"]);
  });
  it("stops at max", () => {
    expect(ciTargets(nodes, [pr(1, "p1"), pr(2, "p2")], "c1", 2)).toEqual(["c1", "p1"]);
  });
  it("handles no PRs and no HEAD", () => {
    expect(ciTargets(nodes, null, null)).toEqual(["c2", "c4"]);
  });
});

describe("ciColor", () => {
  it("maps states to colours", () => {
    expect(ciColor("success")).toBe("text-diff-add");
    expect(ciColor("failure")).toBe("text-diff-remove");
    expect(ciColor("pending")).toBe("text-yellow-400");
    expect(ciColor("neutral")).toBe("text-text-muted");
  });
});
