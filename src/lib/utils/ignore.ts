/** `.gitignore` lines for a file of the Changes panel. */

/** A path as a `.gitignore` pattern that matches only itself. */
export function escapeIgnore(path: string): string {
  let out = path.replace(/[\\*?[\]!#]/g, (c) => `\\${c}`);
  // git drops trailing spaces unless escaped.
  out = out.replace(/ +$/, (spaces) => spaces.replace(/ /g, "\\ "));
  return out;
}

export type IgnoreChoice =
  | { kind: "file"; pattern: string }
  | { kind: "extension"; pattern: string; ext: string }
  | { kind: "folder"; pattern: string; folder: string };

/**
 * What to ignore for `path` (relative to the repository): the file itself,
 * every file with its extension, its folder. Anchored with "/" so a file
 * of the same name elsewhere is not hidden too.
 */
export function ignoreChoices(path: string): IgnoreChoice[] {
  const out: IgnoreChoice[] = [{ kind: "file", pattern: `/${escapeIgnore(path)}` }];
  const name = path.slice(path.lastIndexOf("/") + 1);
  const dot = name.lastIndexOf(".");
  // ".env" has no extension; "a.tar.gz" ignores *.gz.
  if (dot > 0 && dot < name.length - 1) {
    const ext = name.slice(dot + 1);
    out.push({ kind: "extension", pattern: `*.${escapeIgnore(ext)}`, ext });
  }
  const slash = path.lastIndexOf("/");
  if (slash > 0) {
    const folder = path.slice(0, slash);
    out.push({ kind: "folder", pattern: `/${escapeIgnore(folder)}/`, folder });
  }
  return out;
}
