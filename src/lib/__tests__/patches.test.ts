import { describe, it, expect, vi } from "vitest";

vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const { patchName } = await import("$lib/services/patches");

describe("patchName", () => {
  it("makes a file name from a commit subject", () => {
    expect(patchName("feat(ui): add Compare view!")).toBe("feat-ui-add-compare-view");
    expect(patchName("Arreglo: año y señal")).toBe("arreglo-año-y-señal");
    expect(patchName("   ")).toBe("changes");
    expect(patchName("x".repeat(80)).length).toBe(50);
    expect(patchName("a ".repeat(40))).not.toMatch(/-$/);
  });
});
