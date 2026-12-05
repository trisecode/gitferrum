import { listen } from "@tauri-apps/api/event";
import { aiStatus, aiCancel, type AiStatus } from "$lib/services/git";

/** Models offered (the backend accepts the same list); the first is the default. */
export const AI_MODELS = [
  { id: "claude-opus-5-5", label: "Claude Opus 5.5" },
  { id: "claude-sonnet-5-5", label: "Claude Sonnet 5.5" },
  { id: "claude-haiku-5-5", label: "Claude Haiku 5.5" },
] as const;

type Sink = (text: string) => void;

class AiStore {
  status = $state<AiStatus | null>(null);
  model = $state(localStorage.getItem("gitferrum-ai-model") ?? AI_MODELS[0].id);

  #sinks = new Map<string, Sink>();
  #listening: Promise<void> | null = null;
  #next = 0;

  setModel(model: string) {
    this.model = model;
    localStorage.setItem("gitferrum-ai-model", model);
  }

  async refresh(): Promise<AiStatus> {
    this.status = await aiStatus().catch(() => ({ configured: false, source: null }));
    return this.status;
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
