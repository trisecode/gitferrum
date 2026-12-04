import { listen } from "@tauri-apps/api/event";
import type { Credentials, NetworkCall, NetworkProgress } from "$lib/types";
import { networkStore, type NetworkKind } from "$lib/stores/network.svelte";
import { i18n } from "$lib/stores/i18n.svelte";
import { cancelNetworkOp } from "$lib/services/git";

/** Error codes the backend sends as "code: detail". */
export const GIT_ERROR_CODES = [
  "auth-required",
  "ssh-auth",
  "push-rejected",
  "no-upstream",
  "not-fast-forward",
  "cancelled",
  "timeout",
  "not-found",
  "offline",
  "detached-head",
  "no-remote",
  "state-changed",
] as const;

export type GitErrorCode = (typeof GIT_ERROR_CODES)[number];

export function parseGitError(e: unknown): { code: GitErrorCode | null; detail: string } {
  const text = e instanceof Error ? e.message : String(e);
  const m = /^([a-z-]+): ([\s\S]*)$/.exec(text);
  if (m && (GIT_ERROR_CODES as readonly string[]).includes(m[1])) {
    return { code: m[1] as GitErrorCode, detail: m[2] };
  }
  return { code: null, detail: text };
}

/** A readable message for any error a git command returned. */
export function errorMessage(e: unknown): string {
  const { code, detail } = parseGitError(e);
  const t = i18n.t;
  switch (code) {
    case "auth-required":
      return `${t.errAuthRequired}\n${detail}`;
    case "ssh-auth":
      return t.errSshAuth;
    case "push-rejected":
      return t.pushRejected;
    case "no-upstream":
      return t.errNoUpstream(detail);
    case "not-fast-forward":
      return t.errNotFastForward;
    case "cancelled":
      return t.operationCancelled;
    case "timeout":
      return t.errTimeout;
    case "not-found":
      return t.errNotFound;
    case "offline":
      return t.errOffline;
    case "detached-head":
      return t.errDetachedHead;
    case "no-remote":
      return t.noRemoteConfigured;
    case "state-changed":
      return t.errStateChanged;
    default:
      return detail;
  }
}

export function networkLabel(kind: NetworkKind): string {
  const t = i18n.t;
  return { fetch: t.opFetch, pull: t.opPull, push: t.opPush, clone: t.opClone, remote: t.opRemoteUpdate, github: t.opGithub }[kind];
}

/** Returned by `withNetwork` when the user cancelled. */
export const CANCELLED: unique symbol = Symbol("cancelled");

/**
 * Run a network command with progress tracking, cancellation and, when the
 * remote asks for HTTPS credentials, a sign-in prompt and a retry. Other
 * errors are thrown as they are.
 */
export async function withNetwork<T>(
  kind: NetworkKind,
  repoPath: string,
  run: (call: NetworkCall) => Promise<T>,
  { interactive = true }: { interactive?: boolean } = {},
): Promise<T | typeof CANCELLED> {
  const op = networkStore.start(kind, repoPath);
  let credentials: Credentials | null = null;
  try {
    for (;;) {
      try {
        return await run({ opId: op.id, credentials });
      } catch (e) {
        const { code, detail } = parseGitError(e);
        if (code === "cancelled") return CANCELLED;
        if (code !== "auth-required" || !interactive) throw e;
        credentials = await networkStore.requestCredentials(kind, detail, credentials);
        if (!credentials) return CANCELLED;
        networkStore.reset(op.id);
      }
    }
  } finally {
    networkStore.finish(op.id);
  }
}

export async function cancelNetwork(opId: string): Promise<void> {
  networkStore.markCancelling(opId);
  await cancelNetworkOp(opId);
}

/** Forward backend progress events to the store. */
export function listenNetworkProgress(): Promise<() => void> {
  return listen<NetworkProgress>("network-progress", (event) => networkStore.update(event.payload));
}
