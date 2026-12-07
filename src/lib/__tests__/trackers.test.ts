import { describe, it, expect } from "vitest";
import { accountLabel, trackerBranchName, trackerErrorCode } from "$lib/utils/trackers";

describe("trackers", () => {
  it("names accounts", () => {
    expect(accountLabel({ kind: "jira", site: "acme.atlassian.net", username: "a@b.c" })).toBe("Jira · acme.atlassian.net");
    expect(accountLabel({ kind: "linear", site: "", username: "" })).toBe("Linear");
    expect(accountLabel({ kind: "azure", site: "acme", username: "" })).toBe("Azure DevOps · acme");
  });

  it("names a branch after an issue", () => {
    expect(trackerBranchName({ kind: "jira", key: "WEB-7", title: "Login fails on Safari", branch_name: null })).toBe("web-7-login-fails-on-safari");
    expect(trackerBranchName({ kind: "jira", key: "WEB-7", title: "Login fails", branch_name: null }, "feature/")).toBe("feature/web-7-login-fails");
    expect(trackerBranchName({ kind: "azure", key: "12", title: "Exportar a CSV", branch_name: null })).toBe("12-exportar-a-csv");
    expect(trackerBranchName({ kind: "jira", key: "WEB-8", title: "¿?", branch_name: null })).toBe("web-8");
    // Linear's own suggestion wins.
    expect(trackerBranchName({ kind: "linear", key: "ENG-4", title: "x", branch_name: "ana/eng-4-x" }, "feature/")).toBe("ana/eng-4-x");
  });

  it("recognizes the backend's codes", () => {
    expect(trackerErrorCode("tracker-auth")).toBe("auth");
    expect(trackerErrorCode("tracker-not-connected")).toBe("not-connected");
    expect(trackerErrorCode("Git error: Jira: boom [500]")).toBeNull();
  });
});
