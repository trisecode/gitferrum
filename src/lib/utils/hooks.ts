/** Commits a Git hook refused: the backend reports them as `hook-failed: <output>`. */

const PREFIX = "hook-failed:";

/** Everything the hook printed, when `error` is a refused commit; else null. */
export function hookFailure(error: unknown): string | null {
  const msg = String(error);
  const at = msg.indexOf(PREFIX);
  if (at < 0) return null;
  return stripAnsi(msg.slice(at + PREFIX.length)).trim();
}

/** Terminal colors and cursor codes, which linters print even when not on a terminal. */
export function stripAnsi(text: string): string {
  // eslint-disable-next-line no-control-regex
  return text.replace(/\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*(\x07|\x1b\\)/g, "").replace(/\r\n?/g, "\n");
}
