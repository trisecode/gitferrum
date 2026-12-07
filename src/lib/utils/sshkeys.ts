import type { SshKey } from "$lib/types";

/** Services keys can be added to, the open repositories' own hosts first. */
export function sshHosts(repoHosts: string[]): string[] {
  return [...new Set([...repoHosts, "github.com", "gitlab.com", "bitbucket.org"])];
}

/** A file name not taken yet: id_ed25519, then id_ed25519_2, … */
export function freeKeyName(keys: SshKey[], kind: "ed25519" | "rsa"): string {
  const base = `id_${kind}`;
  const taken = new Set(keys.map((k) => k.name));
  if (!taken.has(base)) return base;
  let n = 2;
  while (taken.has(`${base}_${n}`)) n++;
  return `${base}_${n}`;
}

/** The backend's code for a failed key operation, if it is one. */
export type SshErrorCode = "bad-name" | "exists" | "keygen-missing" | "missing" | "in-use" | "scope" | "unknown-host";

export function sshErrorCode(e: unknown): SshErrorCode | null {
  const text = String(e);
  for (const code of ["bad-name", "exists", "keygen-missing", "missing", "key-in-use", "key-scope", "key-unknown-host"] as const) {
    if (text === `ssh-${code}` || text === `Error: ssh-${code}`) return code.replace(/^key-/, "") as SshErrorCode;
  }
  return null;
}
