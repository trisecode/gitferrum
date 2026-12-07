import { describe, it, expect } from "vitest";
import { hookFailure, stripAnsi } from "$lib/utils/hooks";

describe("hook failures", () => {
  it("finds the output of a refused commit", () => {
    expect(hookFailure("hook-failed: lint: 2 problems\na.txt:1 bad")).toBe("lint: 2 problems\na.txt:1 bad");
    expect(hookFailure(new Error("hook-failed: "))).toBe("");
    expect(hookFailure("Git error: nothing to commit")).toBeNull();
  });

  it("drops terminal colors and carriage returns", () => {
    expect(stripAnsi("\x1b[31m✖ eslint\x1b[39m\r\n\x1b[2Kdone\x1b]8;;http://x\x07link\x1b]8;;\x07")).toBe("✖ eslint\ndone" + "link");
  });
});
