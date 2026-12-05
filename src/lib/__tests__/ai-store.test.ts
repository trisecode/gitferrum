import { describe, it, expect, vi, beforeEach } from "vitest";

vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("$lib/services/git", () => ({
  aiCancel: vi.fn(async () => {}),
  aiDetectClis: vi.fn(async () => []),
  aiKeyStatus: vi.fn(async () => ({ configured: false, source: null })),
}));

async function freshStore() {
  vi.resetModules();
  return (await import("$lib/stores/ai.svelte")).aiStore;
}

describe("aiStore", () => {
  beforeEach(() => localStorage.clear());

  it("defaults to the Anthropic API and keeps the model chosen before providers existed", async () => {
    localStorage.setItem("gitferrum-ai-model", "claude-haiku-5-5");
    const ai = await freshStore();
    expect(ai.active).toBe("anthropic");
    expect(ai.spec()).toEqual({ kind: "anthropic", model: "claude-haiku-5-5" });
  });

  it("builds a CLI spec, leaving blank model and path to the CLI", async () => {
    const ai = await freshStore();
    ai.setActive("cli:codex");
    expect(ai.spec()).toEqual({ kind: "cli", cli: "codex", model: null, path: null });
    ai.cli = { ...ai.cli, antigravity: { model: " gemini-4-neon-high ", path: "/opt/agy" } };
    expect(ai.spec("cli:antigravity")).toEqual({
      kind: "cli",
      cli: "antigravity",
      model: "gemini-4-neon-high",
      path: "/opt/agy",
    });
    expect(ai.label("cli:antigravity")).toBe("Antigravity CLI");
    expect(ai.spec("cli:unknown")).toBeNull();
    expect(ai.label("cli:claude")).toBe("Claude Code");
  });

  it("adds, persists and removes OpenAI-compatible providers", async () => {
    let ai = await freshStore();
    const p = ai.addCustom({ name: "Ollama", baseUrl: "http://localhost:11434/v1" });
    ai.updateCustom(p.id, { model: "llama3.3" });
    ai.setActive(`openai:${p.id}`);

    ai = await freshStore();
    expect(ai.label()).toBe("Ollama");
    expect(ai.spec()).toEqual({ kind: "openai", id: p.id, baseUrl: "http://localhost:11434/v1", model: "llama3.3" });
    expect(ai.slot(`openai:${p.id}`)).toEqual({ url: "http://localhost:11434/v1", user: `gitferrum-ai-${p.id}` });

    ai.removeCustom(p.id);
    expect(ai.active).toBe("anthropic");
    expect(ai.spec(`openai:${p.id}`)).toBeNull();
  });

  it("moves a saved Gemini CLI choice to Antigravity CLI", async () => {
    localStorage.setItem(
      "gitferrum-ai",
      JSON.stringify({ active: "cli:gemini", cli: { gemini: { model: "flash", path: "" } }, custom: [] }),
    );
    const ai = await freshStore();
    expect(ai.active).toBe("cli:antigravity");
    expect(Object.keys(ai.cli).sort()).toEqual(["antigravity", "claude", "codex"]);
    expect(ai.spec()).toEqual({ kind: "cli", cli: "antigravity", model: null, path: null });
  });

  it("keeps the commit message language and drops unknown ones", async () => {
    let ai = await freshStore();
    expect(ai.commitLanguage).toBe("auto");
    ai.commitLanguage = "es";
    ai.save();
    ai = await freshStore();
    expect(ai.commitLanguage).toBe("es");
    localStorage.setItem("gitferrum-ai", JSON.stringify({ active: "anthropic", commitLanguage: "klingon" }));
    ai = await freshStore();
    expect(ai.commitLanguage).toBe("auto");
  });

  it("survives broken saved settings", async () => {
    localStorage.setItem("gitferrum-ai", "{not json");
    const ai = await freshStore();
    expect(ai.active).toBe("anthropic");
    expect(ai.custom).toEqual([]);
  });
});
