import type { Identity, Profile, SavedProfile } from "$lib/types";

/**
 * A remote URL reduced to `host/path`, lower case, without scheme, user,
 * port or `.git`: `git@github.com:Acme/app.git` → `github.com/acme/app`.
 */
export function normalizeRemoteUrl(url: string): string {
  let u = url.trim().toLowerCase();
  u = u.replace(/^[a-z][a-z0-9+.-]*:\/\//, ""); // scheme
  u = u.replace(/^[^@/]+@/, ""); // user@
  // scp-like `host:path` (but not `host:port/`)
  u = u.replace(/^([^/:]+):(?!\d+\/)/, "$1/");
  u = u.replace(/^([^/:]+):\d+\//, "$1/"); // port
  u = u.replace(/\.git$/, "").replace(/\/+$/, "");
  return u;
}

/**
 * Whether a remote URL matches a pattern. Patterns are matched against the
 * normalized URL; `*` stands for any run of characters. A pattern without
 * `*` matches the URL itself or anything under it (`github.com/acme`
 * matches `github.com/acme/app`).
 */
export function matchesRemote(url: string, pattern: string): boolean {
  const p = normalizeRemoteUrl(pattern);
  if (!p) return false;
  const u = normalizeRemoteUrl(url);
  if (!p.includes("*")) return u === p || u.startsWith(p + "/");
  const re = new RegExp("^" + p.split("*").map(escapeRegExp).join(".*") + "$");
  return re.test(u);
}

function escapeRegExp(s: string): string {
  return s.replace(/[.+?^${}()|[\]\\]/g, "\\$&");
}

/** The first profile with a pattern matching one of the remote URLs. */
export function suggestProfile(profiles: SavedProfile[], remoteUrls: string[]): SavedProfile | null {
  return (
    profiles.find((p) => p.remotePatterns.some((pat) => remoteUrls.some((url) => matchesRemote(url, pat)))) ??
    null
  );
}

/** The saved profile an identity corresponds to (same name, email and key). */
export function activeProfile(profiles: SavedProfile[], identity: Identity | null): SavedProfile | null {
  if (!identity) return null;
  return (
    profiles.find(
      (p) =>
        p.name === identity.name &&
        p.email.toLowerCase() === identity.email.toLowerCase() &&
        (p.signingKey ?? "") === (identity.signing_key ?? ""),
    ) ?? null
  );
}

/** The part of a saved profile the backend writes to git config. */
export function toProfile(p: SavedProfile): Profile {
  const blank = (s: string | null) => (s && s.trim() ? s.trim() : null);
  return {
    name: p.name.trim(),
    email: p.email.trim(),
    signingKey: blank(p.signingKey),
    signingFormat: p.signingFormat,
    sign: p.sign,
    sshKey: blank(p.sshKey),
  };
}

/** Why a profile cannot be applied, or null when it can. */
export function profileProblem(p: SavedProfile): "name" | "email" | "key" | null {
  if (!p.name.trim()) return "name";
  if (!/^[^\s@]+@[^\s@]+$/.test(p.email.trim())) return "email";
  if (p.sign && !p.signingKey?.trim()) return "key";
  return null;
}

export function newProfile(identity?: Identity | null): SavedProfile {
  const format = identity?.signing_format;
  return {
    id: crypto.randomUUID(),
    label: "",
    name: identity?.name ?? "",
    email: identity?.email ?? "",
    signingKey: identity?.signing_key ?? null,
    signingFormat: format === "ssh" || format === "x509" || format === "openpgp" ? format : null,
    sign: identity?.sign_commits ?? false,
    sshKey: null,
    remotePatterns: [],
  };
}

/** Saved profiles from storage, dropping anything malformed. */
export function parseProfiles(raw: string | null): SavedProfile[] {
  if (!raw) return [];
  try {
    const data = JSON.parse(raw);
    if (!Array.isArray(data)) return [];
    return data
      .filter((p) => p && typeof p.id === "string" && typeof p.name === "string" && typeof p.email === "string")
      .map((p) => ({ ...newProfile(), ...p, remotePatterns: Array.isArray(p.remotePatterns) ? p.remotePatterns : [] }));
  } catch {
    return [];
  }
}
