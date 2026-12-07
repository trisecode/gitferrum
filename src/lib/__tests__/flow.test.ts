import { describe, it, expect } from "vitest";
import { flowKindOf, flowBase, flowTargets, flowBranches } from "$lib/utils/flow";

const c = { main: "main", develop: "develop", feature: "feature/", release: "release/", hotfix: "hotfix/", version_tag: "v" };

describe("git flow", () => {
  it("knows a flow branch by its prefix", () => {
    expect(flowKindOf(c, "feature/login")).toEqual({ kind: "feature", name: "login" });
    expect(flowKindOf(c, "release/1.2.0")).toEqual({ kind: "release", name: "1.2.0" });
    expect(flowKindOf(c, "feature/")).toBeNull();
    expect(flowKindOf(c, "develop")).toBeNull();
    expect(flowKindOf(c, "features/x")).toBeNull();
  });

  it("says where a kind starts and where it is merged", () => {
    expect(flowBase(c, "feature")).toBe("develop");
    expect(flowBase(c, "release")).toBe("develop");
    expect(flowBase(c, "hotfix")).toBe("main");
    expect(flowTargets(c, "feature")).toEqual(["develop"]);
    expect(flowTargets(c, "hotfix")).toEqual(["main", "develop"]);
  });

  it("groups branches by kind", () => {
    expect(flowBranches(c, ["main", "feature/b", "hotfix/1.0.1", "feature/a", "develop"])).toEqual({
      feature: ["feature/a", "feature/b"],
      release: [],
      hotfix: ["hotfix/1.0.1"],
    });
  });
});
