import { listen } from "@tauri-apps/api/event";
import { terminalOpen, terminalWrite, terminalResize, terminalClose } from "$lib/services/git";

/** One shell of the integrated terminal. */
export interface TerminalSession {
  /** Id from the backend. */
  id: number;
  repoPath: string;
  title: string;
  exited: boolean;
}

type Sink = (data: string) => void;

class TerminalStore {
  sessions = $state<TerminalSession[]>([]);
  /** Session shown per repository. */
  active = $state<Record<string, number>>({});

  /** Where each session's output goes (its xterm), and what arrived before it was attached. */
  #sinks = new Map<number, Sink>();
  #buffered = new Map<number, string[]>();
  #listening: Promise<void> | null = null;
  /** Input waiting for the write in flight ("" = one in flight, nothing queued). */
  #pending = new Map<number, string>();

  /** Start routing backend output; once per app. */
  listen(): Promise<void> {
    this.#listening ??= (async () => {
      await listen<{ id: number; data: string }>("terminal-output", (e) => {
        const { id, data } = e.payload;
        const sink = this.#sinks.get(id);
        if (sink) sink(data);
        else this.#buffered.set(id, [...(this.#buffered.get(id) ?? []), data]);
      });
      await listen<{ id: number }>("terminal-exit", (e) => {
        const s = this.sessions.find((x) => x.id === e.payload.id);
        if (s) s.exited = true;
      });
    })();
    return this.#listening;
  }

  forRepo(repoPath: string): TerminalSession[] {
    return this.sessions.filter((s) => s.repoPath === repoPath);
  }

  async open(repoPath: string, cols: number, rows: number, shell: string): Promise<TerminalSession> {
    await this.listen();
    const id = await terminalOpen(repoPath, cols, rows, shell);
    const n = this.forRepo(repoPath).length + 1;
    const session: TerminalSession = { id, repoPath, title: n === 1 ? "shell" : `shell ${n}`, exited: false };
    this.sessions = [...this.sessions, session];
    this.active = { ...this.active, [repoPath]: id };
    return this.sessions[this.sessions.length - 1];
  }

  /** Send output of `id` to `sink`, flushing what arrived before. */
  attach(id: number, sink: Sink) {
    this.#sinks.set(id, sink);
    for (const d of this.#buffered.get(id) ?? []) sink(d);
    this.#buffered.delete(id);
  }

  detach(id: number) {
    this.#sinks.delete(id);
  }

  /**
   * Send typed input. Calls are async and may run in parallel, so one write
   * is in flight per session at a time; keys typed meanwhile go together in
   * the next, in order.
   */
  write(id: number, data: string) {
    const pending = this.#pending.get(id);
    if (pending !== undefined) {
      this.#pending.set(id, pending + data);
      return;
    }
    this.#pending.set(id, "");
    const send = (chunk: string): Promise<void> =>
      terminalWrite(id, chunk)
        .catch(() => {})
        .then(() => {
          const next = this.#pending.get(id);
          if (next) {
            this.#pending.set(id, "");
            return send(next);
          }
          this.#pending.delete(id);
        });
    void send(data);
  }

  resize(id: number, cols: number, rows: number) {
    return terminalResize(id, cols, rows).catch(() => {});
  }

  async close(id: number) {
    const s = this.sessions.find((x) => x.id === id);
    this.#sinks.delete(id);
    this.#buffered.delete(id);
    this.#pending.delete(id);
    this.sessions = this.sessions.filter((x) => x.id !== id);
    if (s && this.active[s.repoPath] === id) {
      const next = this.forRepo(s.repoPath).at(-1);
      const active = { ...this.active };
      if (next) active[s.repoPath] = next.id;
      else delete active[s.repoPath];
      this.active = active;
    }
    await terminalClose(id).catch(() => {});
  }
}

export const terminalStore = new TerminalStore();
