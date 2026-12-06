import { describe, it, expect, vi } from "vitest";

vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const { splitPullRequest } = await import("$lib/services/ai");

describe("splitPullRequest", () => {
  it("takes the first line as the title and the rest as the description", () => {
    expect(splitPullRequest("Add dark mode\n\n## Summary\n\nA theme.\n")).toEqual({
      title: "Add dark mode",
      body: "## Summary\n\nA theme.",
    });
  });

  it("drops headings, bold and a Title: prefix from the title", () => {
    expect(splitPullRequest("# Add dark mode\n\nBody").title).toBe("Add dark mode");
    expect(splitPullRequest("**Add dark mode**\nBody").title).toBe("Add dark mode");
    expect(splitPullRequest("Title: Add dark mode\n\nBody").title).toBe("Add dark mode");
  });

  it("handles a reply still streaming", () => {
    expect(splitPullRequest("  Add da")).toEqual({ title: "Add da", body: "" });
    expect(splitPullRequest("Add dark mode\n")).toEqual({ title: "Add dark mode", body: "" });
  });
});
