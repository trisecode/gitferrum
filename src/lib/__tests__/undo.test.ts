import { describe, it, expect, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => null) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

const { describeUndo } = await import("$lib/services/repo-actions");
const { i18n } = await import("$lib/stores/i18n.svelte");

describe("describeUndo", () => {
  const step = { head: "a", target: "b", mode: "soft" as const, pushed: false };

  it("names the action and what it was", () => {
    expect(describeUndo({ ...step, kind: "commit", summary: "fix login" })).toBe(
      `${i18n.t.undoKinds.commit}: fix login`,
    );
    expect(describeUndo({ ...step, kind: "rebase", summary: "" })).toBe(i18n.t.undoKinds.rebase);
  });

  it("has a label for every kind in every locale", async () => {
    const kinds = ["commit", "amend", "checkout", "reset", "merge", "pull", "rebase", "cherry-pick", "revert", "other"];
    for (const mod of [await import("$lib/i18n/en"), await import("$lib/i18n/es"), await import("$lib/i18n/pt")]) {
      for (const k of kinds) expect(mod.default.undoKinds[k]).toBeTruthy();
    }
  });
});
