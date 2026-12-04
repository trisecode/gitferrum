import { describe, it, expect, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => true) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

const { parseGitError, errorMessage, withNetwork, CANCELLED } = await import("$lib/services/network");
const { networkStore } = await import("$lib/stores/network.svelte");
const { i18n } = await import("$lib/stores/i18n.svelte");

describe("parseGitError", () => {
  it("splits known codes from their detail", () => {
    expect(parseGitError("auth-required: fatal: x\ny")).toEqual({ code: "auth-required", detail: "fatal: x\ny" });
    expect(parseGitError(new Error("no-upstream: feature"))).toEqual({ code: "no-upstream", detail: "feature" });
  });

  it("leaves other errors alone", () => {
    expect(parseGitError("Git error: boom")).toEqual({ code: null, detail: "Git error: boom" });
    expect(parseGitError("weird-code: x")).toEqual({ code: null, detail: "weird-code: x" });
  });

  it("builds readable messages", () => {
    expect(errorMessage("no-upstream: feature")).toBe(i18n.t.errNoUpstream("feature"));
    expect(errorMessage("Git error: boom")).toBe("Git error: boom");
  });
});

describe("withNetwork", () => {
  it("prompts for credentials on auth failure and retries with them", async () => {
    const calls: unknown[] = [];
    const run = vi.fn(async (call: { opId?: string; credentials?: unknown }) => {
      calls.push(call.credentials ?? null);
      if (!call.credentials) throw "auth-required: fatal: Authentication failed";
      return "done";
    });

    const pending = withNetwork("push", "/repo", run);
    await vi.waitFor(() => expect(networkStore.credentialRequest).not.toBeNull());
    expect(networkStore.forRepo("/repo")?.kind).toBe("push");
    expect(networkStore.credentialRequest?.retry).toBe(false);

    const creds = { username: "me", password: "tok", remember: false };
    networkStore.credentialRequest!.resolve(creds);
    await expect(pending).resolves.toBe("done");
    expect(calls).toEqual([null, creds]);
    expect(networkStore.forRepo("/repo")).toBeUndefined();
  });

  it("returns CANCELLED when the sign-in is dismissed or the command is cancelled", async () => {
    const pending = withNetwork("fetch", "/r", async () => {
      throw "auth-required: x";
    });
    await vi.waitFor(() => expect(networkStore.credentialRequest).not.toBeNull());
    networkStore.credentialRequest!.resolve(null);
    await expect(pending).resolves.toBe(CANCELLED);

    await expect(
      withNetwork("fetch", "/r", async () => {
        throw "cancelled: Operation cancelled";
      }),
    ).resolves.toBe(CANCELLED);
  });

  it("does not prompt when not interactive, and rethrows other errors", async () => {
    await expect(
      withNetwork("fetch", "/r", async () => {
        throw "auth-required: x";
      }, { interactive: false }),
    ).rejects.toBe("auth-required: x");
    expect(networkStore.credentialRequest).toBeNull();

    await expect(
      withNetwork("pull", "/r", async () => {
        throw "Git error: boom";
      }),
    ).rejects.toBe("Git error: boom");
    expect(networkStore.ops).toEqual([]);
  });
});
