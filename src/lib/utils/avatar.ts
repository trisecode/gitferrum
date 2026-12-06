/** Author pictures: initials on a color of their own, and, when the user
 * turns it on, a photo from Gravatar or GitHub. */

/** One or two letters for a name ("Ada Lovelace" → "AL"). */
export function initials(name: string, email = ""): string {
  const words = name
    .trim()
    .split(/[\s._-]+/)
    .filter((w) => /\p{L}|\p{N}/u.test(w));
  const letter = (w: string) => [...w].find((c) => /\p{L}|\p{N}/u.test(c)) ?? "";
  if (words.length >= 2) return (letter(words[0]) + letter(words[words.length - 1])).toUpperCase();
  if (words.length === 1) return letter(words[0]).toUpperCase();
  return letter(email).toUpperCase() || "?";
}

/** A hue from 0 to 359, the same for the same email. */
export function hueFor(key: string): number {
  let h = 2166136261;
  for (const c of key.trim().toLowerCase()) {
    h ^= c.codePointAt(0)!;
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0) % 360;
}

/** GitHub's no-reply addresses map straight to the account's picture. */
export function githubAvatarUrl(email: string, size: number): string | null {
  const e = email.trim().toLowerCase();
  const withId = /^(\d+)\+[^@]+@users\.noreply\.github\.com$/.exec(e);
  if (withId) return `https://avatars.githubusercontent.com/u/${withId[1]}?s=${size}&v=4`;
  const old = /^([a-z0-9-]+)@users\.noreply\.github\.com$/.exec(e);
  if (old) return `https://github.com/${old[1]}.png?size=${size}`;
  return null;
}

async function sha256(text: string): Promise<string> {
  const bytes = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text)));
  return [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("");
}

/** Gravatar's picture for an email; "404" when there is none, so the
 * initials stay. Only the email's SHA-256 hash is sent. */
export async function gravatarUrl(email: string, size: number): Promise<string> {
  return `https://gravatar.com/avatar/${await sha256(email.trim().toLowerCase())}?s=${size}&d=404`;
}

/** Where a photo is looked for, without asking anything yet. */
export async function photoUrl(email: string, size: number): Promise<string | null> {
  if (!email.includes("@")) return null;
  return githubAvatarUrl(email, size) ?? (await gravatarUrl(email, size));
}
