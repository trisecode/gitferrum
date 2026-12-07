/** Co-authors credited in a commit message as `Co-authored-by:` trailers. */

export interface CoAuthor {
  name: string;
  email: string;
}

export const CO_AUTHOR_KEY = "Co-authored-by";

export function formatCoAuthor(a: CoAuthor): string {
  return `${a.name} <${a.email}>`;
}

/** `Name <email>` as typed by hand; null when it is not one. */
export function parseCoAuthor(text: string): CoAuthor | null {
  const m = /^\s*([^<>]*?)\s*<\s*([^<>\s]+@[^<>\s]+)\s*>\s*$/.exec(text);
  if (!m) return null;
  return { name: m[1] || m[2], email: m[2] };
}

/** Emails (lowercase) already credited in `message`. */
export function coAuthorsIn(message: string): Set<string> {
  const out = new Set<string>();
  const re = new RegExp(`^${CO_AUTHOR_KEY}:\\s*(.*)$`, "gim");
  for (const m of message.matchAll(re)) {
    const a = parseCoAuthor(m[1]);
    if (a) out.add(a.email.toLowerCase());
  }
  return out;
}

const TRAILER = /^[A-Za-z0-9-]+:\s+\S/;

/**
 * The message with a trailer for each co-author it does not credit yet:
 * added to its trailer block when it ends with one, else after a blank line.
 */
export function withCoAuthors(message: string, coAuthors: CoAuthor[]): string {
  const body = message.replace(/\s+$/, "");
  const present = coAuthorsIn(body);
  const seen = new Set<string>();
  const lines: string[] = [];
  for (const a of coAuthors) {
    const key = a.email.toLowerCase();
    if (present.has(key) || seen.has(key)) continue;
    seen.add(key);
    lines.push(`${CO_AUTHOR_KEY}: ${formatCoAuthor(a)}`);
  }
  if (lines.length === 0) return body;
  const paragraphs = body.split(/\n\s*\n/);
  const last = paragraphs[paragraphs.length - 1].split("\n");
  const endsWithTrailers = paragraphs.length > 1 && last.every((l) => TRAILER.test(l));
  return body + (endsWithTrailers ? "\n" : "\n\n") + lines.join("\n");
}

/** Authors matching `query` by name or email, leaving out `exclude` (emails), at most `limit`. */
export function matchAuthors<T extends CoAuthor>(authors: T[], query: string, exclude: Iterable<string>, limit = 8): T[] {
  const skip = new Set([...exclude].map((e) => e.toLowerCase()));
  const q = query.trim().toLowerCase();
  return authors
    .filter((a) => !skip.has(a.email.toLowerCase()))
    .filter((a) => !q || a.name.toLowerCase().includes(q) || a.email.toLowerCase().includes(q))
    .slice(0, limit);
}
