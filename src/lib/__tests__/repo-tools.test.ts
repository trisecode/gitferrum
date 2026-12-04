import { describe, it, expect, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

const { bisectMarkOf, joinPath } = await import("$lib/services/repo-tools");
import type { BisectState } from "$lib/types";

const state = (over: Partial<BisectState> = {}): BisectState => ({
  active: true,
  bad: "b",
  good: ["g1", "g2"],
  skipped: ["s"],
  current: "c",
  remaining: 3,
  steps: 2,
  culprit: null,
  only_skipped_left: false,
  ...over,
});

describe("bisectMarkOf", () => {
  it("labels known commits", () => {
    expect(bisectMarkOf(state(), "b")).toBe("bad");
    expect(bisectMarkOf(state(), "g2")).toBe("good");
    expect(bisectMarkOf(state(), "s")).toBe("skip");
    expect(bisectMarkOf(state(), "c")).toBeNull();
    expect(bisectMarkOf(null, "b")).toBeNull();
  });
});

describe("joinPath", () => {
  it("joins without doubling slashes", () => {
    expect(joinPath("/r/repo/", "/vendor/lib")).toBe("/r/repo/vendor/lib");
    expect(joinPath("/r/repo", "lib")).toBe("/r/repo/lib");
  });
});
