import { listen } from "@tauri-apps/api/event";
import {
  aiCancel,
  aiDetectClis,
  aiKeyStatus,
  type CliInfo,
  type CliKind,
  type KeySlot,
  type KeyStatus,
  type ProviderSpec,
} from "$lib/services/git";

/** Anthropic API models (the backend accepts the same list); the first is the default. */
export const ANTHROPIC_MODELS = [
  { id: "claude-opus-5-5", label: "Claude Opus 5.5" },
  { id: "claude-sonnet-5-5", label: "Claude Sonnet 5.5" },
  { id: "claude-haiku-5-5", label: "Claude Haiku 5.5" },
] as const;

/** Assistants used through their own CLI and the user's subscription. */
export const CLIS: Record<CliKind, { name: string; plan: string; login: string; install: string; models: string[] }> = {
  claude: {
    name: "Claude Code",
    plan: "Claude Pro / Max",
    login: "claude  →  /login",
    install: "https://claude.com/claude-code",
    models: ["sonnet", "opus", "haiku"],
  },
  codex: {
    name: "Codex",
    plan: "ChatGPT Plus / Pro",
    login: "codex login",
    install: "https://developers.openai.com/codex/cli",
    models: [],
  },
  antigravity: {
    name: "Antigravity CLI",
    plan: "Google AI (Gemini)",
    login: "agy",
    install: "https://antigravity.google/docs/getting-started/",
    models: ["gemini-4-hydrogen-high", "gemini-4-hydrogen-medium", "gemini-4-hydrogen-low", "gemini-4-neon-high", "gemini-3.8-flash-high"],
  },
};
export const CLI_KINDS = Object.keys(CLIS) as CliKind[];

/** Starting points for an OpenAI-compatible provider. */
export const OPENAI_PRESETS: { name: string; baseUrl: string; local?: boolean }[] = [
  { name: "OpenAI", baseUrl: "https://api.openai.com/v1" },
  { name: "OpenRouter", baseUrl: "https://openrouter.ai/api/v1" },
  { name: "Groq", baseUrl: "https://api.groq.com/openai/v1" },
  { name: "DeepSeek", baseUrl: "https://api.deepseek.com/v1" },
  { name: "Mistral", baseUrl: "https://api.mistral.ai/v1" },
  { name: "xAI", baseUrl: "https://api.x.ai/v1" },
  { name: "Together", baseUrl: "https://api.together.xyz/v1" },
  { name: "Ollama", baseUrl: "http://localhost:11434/v1", local: true },
  { name: "LM Studio", baseUrl: "http://localhost:1234/v1", local: true },
];

export interface CustomProvider {
  id: string;
  name: string;
  baseUrl: string;
  model: string;
}

/** Commit message language: follow the history, the app's language, or a code. */
export const COMMIT_LANGUAGES = ["auto", "app", "en", "es", "pt", "fr", "de", "it"] as const;
export type CommitLanguage = (typeof COMMIT_LANGUAGES)[number];

interface Saved {
  active: string;
  commitLanguage: CommitLanguage;
  anthropicModel: string;
  cli: Record<CliKind, { model: string; path: string }>;
  custom: CustomProvider[];
}

const STORAGE_KEY = "gitferrum-ai";

function load(): Saved {
  const defaults: Saved = {
    active: "anthropic",
    commitLanguage: "auto",
    anthropicModel: localStorage.getItem("gitferrum-ai-model") ?? ANTHROPIC_MODELS[0].id,
    cli: { claude: { model: "", path: "" }, codex: { model: "", path: "" }, antigravity: { model: "", path: "" } },
    custom: [],
  };
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return defaults;
    const s = JSON.parse(raw) as Partial<Saved>;
    // Gemini CLI gave way to Antigravity CLI; other unknown tools are dropped.
    let active = typeof s.active === "string" ? s.active : defaults.active;
    if (active === "cli:gemini") active = "cli:antigravity";
    const cli = { ...defaults.cli };
    for (const k of Object.keys(cli) as CliKind[]) {
      const c = s.cli?.[k];
      if (c && typeof c.model === "string" && typeof c.path === "string") cli[k] = { model: c.model, path: c.path };
    }
    const lang = (COMMIT_LANGUAGES as readonly string[]).includes(s.commitLanguage as string)
      ? (s.commitLanguage as CommitLanguage)
      : defaults.commitLanguage;
    return {
      active,
      commitLanguage: lang,
      anthropicModel: s.anthropicModel ?? defaults.anthropicModel,
      cli,
      custom: Array.isArray(s.custom) ? s.custom : [],
    };
  } catch {
    return defaults;
  }
}

/** Provider ids: "anthropic", "cli:<kind>", "openai:<id>". */
export function providerId(spec: { kind: "anthropic" } | { kind: "cli"; cli: CliKind } | { kind: "openai"; id: string }): string {
  return spec.kind === "anthropic" ? "anthropic" : spec.kind === "cli" ? `cli:${spec.cli}` : `openai:${spec.id}`;
}

export function anthropicSlot(): KeySlot {
  return { url: "https://api.anthropic.com", user: "api-key" };
}

export function customSlot(p: CustomProvider): KeySlot {
  return { url: p.baseUrl, user: `gitferrum-ai-${p.id}` };
}

type Sink = (text: string) => void;

class AiStore {
  #saved = load();
  active = $state(this.#saved.active);
  commitLanguage = $state<CommitLanguage>(this.#saved.commitLanguage);
  anthropicModel = $state(this.#saved.anthropicModel);
  cli = $state(this.#saved.cli);
  custom = $state<CustomProvider[]>(this.#saved.custom);

  /** Installed CLIs (null until detected). */
  clis = $state<CliInfo[] | null>(null);
  /** Key status per provider id. */
  keys = $state<Record<string, KeyStatus>>({});

  #sinks = new Map<string, Sink>();
  #listening: Promise<void> | null = null;
  #next = 0;

  save() {
    const data: Saved = {
      active: this.active,
      commitLanguage: this.commitLanguage,
      anthropicModel: this.anthropicModel,
      cli: $state.snapshot(this.cli),
      custom: $state.snapshot(this.custom),
    };
    localStorage.setItem(STORAGE_KEY, JSON.stringify(data));
  }

  setActive(id: string) {
    this.active = id;
    this.save();
  }

  /** The request target for a provider id (the active one by default). */
  spec(id = this.active): ProviderSpec | null {
    if (id === "anthropic") return { kind: "anthropic", model: this.anthropicModel };
    if (id.startsWith("cli:")) {
      const cli = id.slice(4) as CliKind;
      if (!CLIS[cli]) return null;
      const c = this.cli[cli];
      return { kind: "cli", cli, model: c.model.trim() || null, path: c.path.trim() || null };
    }
    if (id.startsWith("openai:")) {
      const p = this.custom.find((x) => x.id === id.slice(7));
      return p ? { kind: "openai", id: p.id, baseUrl: p.baseUrl.trim(), model: p.model.trim() } : null;
    }
    return null;
  }

  /** A readable name for a provider id. */
  label(id = this.active): string {
    if (id === "anthropic") return "Anthropic API";
    if (id.startsWith("cli:")) return CLIS[id.slice(4) as CliKind]?.name ?? id;
    return this.custom.find((x) => `openai:${x.id}` === id)?.name ?? id;
  }

  async detect(): Promise<void> {
    const paths: Record<string, string> = {};
    for (const k of CLI_KINDS) if (this.cli[k].path.trim()) paths[k] = this.cli[k].path.trim();
    this.clis = await aiDetectClis(paths).catch(() => []);
  }

  installed(kind: CliKind): CliInfo | null {
    return this.clis?.find((c) => c.cli === kind && c.path) ?? null;
  }

  async refreshKey(id: string): Promise<void> {
    const slot = this.slot(id);
    if (!slot) return;
    const status = await aiKeyStatus(slot).catch(() => ({ configured: false, source: null }) as KeyStatus);
    this.keys = { ...this.keys, [id]: status };
  }

  slot(id: string): KeySlot | null {
    if (id === "anthropic") return anthropicSlot();
    const p = this.custom.find((x) => `openai:${x.id}` === id);
    return p ? customSlot(p) : null;
  }

  addCustom(preset: { name: string; baseUrl: string }): CustomProvider {
    const p: CustomProvider = { id: Math.random().toString(36).slice(2, 10), name: preset.name, baseUrl: preset.baseUrl, model: "" };
    this.custom = [...this.custom, p];
    this.save();
    return p;
  }

  updateCustom(id: string, patch: Partial<Omit<CustomProvider, "id">>) {
    this.custom = this.custom.map((p) => (p.id === id ? { ...p, ...patch } : p));
    this.save();
  }

  removeCustom(id: string) {
    this.custom = this.custom.filter((p) => p.id !== id);
    if (this.active === `openai:${id}`) this.active = "anthropic";
    this.save();
  }

  #listen(): Promise<void> {
    this.#listening ??= listen<{ id: string; text: string }>("ai-delta", (e) => {
      this.#sinks.get(e.payload.id)?.(e.payload.text);
    }).then(() => {});
    return this.#listening;
  }

  /**
   * Run a request that streams under a fresh id: `onText` gets each piece
   * as it arrives, `onId` the id (for `cancel`).
   */
  async stream<T>(start: (id: string) => Promise<T>, onText: Sink, onId?: (id: string) => void): Promise<T> {
    await this.#listen();
    const id = `ai-${Date.now()}-${++this.#next}`;
    this.#sinks.set(id, onText);
    onId?.(id);
    try {
      return await start(id);
    } finally {
      this.#sinks.delete(id);
    }
  }

  /** Stop a request in flight: its promise rejects with "cancelled". */
  cancel(id: string) {
    void aiCancel(id).catch(() => {});
  }
}

export const aiStore = new AiStore();
