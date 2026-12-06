/**
 * End-to-end test mode (VITE_E2E=1): Tauri's IPC is replaced so every
 * command goes over HTTP to the e2e bridge (the real Rust commands on Tauri's
 * mock runtime), proxied by Vite at /__e2e. Plugins that need a native
 * window (dialogs, updater, shell) are answered here; tests steer them via
 * `window.__e2e`.
 */
import { mockIPC } from "@tauri-apps/api/mocks";

export interface E2EControls {
  /** What the next file or folder picker (open or save) returns (null = cancelled). */
  nextDialog: string | null;
  /** URLs passed to the shell plugin's open(). */
  opened: string[];
  /** Commands invoked, in order (for assertions). */
  calls: { cmd: string; args: unknown }[];
}

declare global {
  interface Window {
    __e2e: E2EControls;
    __TAURI_INTERNALS__: { invoke: (cmd: string, args?: unknown) => Promise<unknown> };
  }
}

async function bridge(cmd: string, args: unknown): Promise<unknown> {
  const res = await fetch("/__e2e/invoke", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ cmd, args }),
  });
  const body = await res.json();
  if ("err" in body) throw body.err;
  return body.ok;
}

export function installE2EBridge() {
  const controls: E2EControls = { nextDialog: null, opened: [], calls: [] };
  window.__e2e = controls;

  mockIPC(
    async (cmd, args) => {
      controls.calls.push({ cmd, args });
      switch (cmd) {
        case "plugin:dialog|save":
        case "plugin:dialog|open": {
          const picked = controls.nextDialog;
          controls.nextDialog = null;
          return picked;
        }
        case "plugin:updater|check":
          return null;
        case "plugin:app|version":
          return "0.0.0-e2e";
        case "plugin:shell|open":
          controls.opened.push(String((args as { path?: string })?.path ?? ""));
          return null;
        case "plugin:process|restart":
        case "plugin:process|exit":
          return null;
      }
      return bridge(cmd, args);
    },
    { shouldMockEvents: true },
  );

  // Forward events the backend emitted (file watcher, network progress,
  // terminal output), in order, each once.
  let after = 0;
  const poll = async () => {
    try {
      const res = await fetch(`/__e2e/events?after=${after}`);
      const body: { next: number; events: { event: string; payload: unknown }[] } = await res.json();
      after = body.next;
      for (const e of body.events) {
        await window.__TAURI_INTERNALS__.invoke("plugin:event|emit", e);
      }
    } catch {
      // Bridge restarting; try again on the next tick.
    }
    setTimeout(poll, 200);
  };
  poll();
}
