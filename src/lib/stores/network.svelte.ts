import type { Credentials, NetworkProgress } from "$lib/types";

export type NetworkKind = "fetch" | "pull" | "push" | "clone" | "remote" | "github";

/** A network command running in the background. */
export interface NetworkOp {
  id: string;
  kind: NetworkKind;
  /** Repository it belongs to (the destination folder for a clone). */
  repoPath: string;
  phase: string | null;
  percent: number | null;
  cancelling: boolean;
}

export interface CredentialRequest {
  kind: NetworkKind;
  detail: string;
  /** The previous attempt's credentials were rejected. */
  retry: boolean;
  /** Username to prefill. */
  username: string;
  resolve: (credentials: Credentials | null) => void;
}

export interface PushRejection {
  remote: string;
  branch: string;
  setUpstream: boolean;
}

class NetworkStore {
  ops = $state<NetworkOp[]>([]);
  credentialRequest = $state<CredentialRequest | null>(null);
  pushRejected = $state<PushRejection | null>(null);

  start(kind: NetworkKind, repoPath: string): NetworkOp {
    const op: NetworkOp = { id: crypto.randomUUID(), kind, repoPath, phase: null, percent: null, cancelling: false };
    this.ops = [...this.ops, op];
    return op;
  }

  update(p: NetworkProgress) {
    this.ops = this.ops.map((op) => (op.id === p.id ? { ...op, phase: p.phase, percent: p.percent } : op));
  }

  reset(id: string) {
    this.ops = this.ops.map((op) => (op.id === id ? { ...op, phase: null, percent: null } : op));
  }

  markCancelling(id: string) {
    this.ops = this.ops.map((op) => (op.id === id ? { ...op, cancelling: true } : op));
  }

  finish(id: string) {
    this.ops = this.ops.filter((op) => op.id !== id);
  }

  forRepo(repoPath: string | null | undefined): NetworkOp | undefined {
    return repoPath ? this.ops.find((op) => op.repoPath === repoPath) : undefined;
  }

  /** Ask the user for credentials; resolves null when they cancel. */
  requestCredentials(kind: NetworkKind, detail: string, previous: Credentials | null): Promise<Credentials | null> {
    // Only one dialog at a time: a second request waits for the first.
    this.credentialRequest?.resolve(null);
    return new Promise((resolve) => {
      this.credentialRequest = {
        kind,
        detail,
        retry: previous !== null,
        username: previous?.username ?? "",
        resolve: (c) => {
          this.credentialRequest = null;
          resolve(c);
        },
      };
    });
  }
}

export const networkStore = new NetworkStore();
