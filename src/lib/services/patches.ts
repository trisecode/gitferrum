import { save } from "@tauri-apps/plugin-dialog";
import { formatPatches, savePatches } from "$lib/services/git";
import { errorMessage } from "$lib/services/network";
import { repoStore } from "$lib/stores/repo.svelte";
import { toastStore } from "$lib/stores/toast.svelte";
import { i18n } from "$lib/stores/i18n.svelte";

/** Copy the commits (oldest first) as a patch, for a chat, an issue or a mail. */
export async function copyPatch(oids: string[]): Promise<void> {
  const repo = repoStore.activeRepo;
  if (!repo || oids.length === 0) return;
  try {
    await navigator.clipboard.writeText(await formatPatches(repo.repoPath, oids));
    toastStore.success(i18n.t.patchCopied(oids.length));
  } catch (e) {
    toastStore.error(errorMessage(e));
  }
}

/** Save the commits (oldest first) as one patch file, asking where. */
export async function savePatch(oids: string[], name: string): Promise<void> {
  const repo = repoStore.activeRepo;
  if (!repo || oids.length === 0) return;
  const dest = await save({
    defaultPath: `${name}.patch`,
    filters: [{ name: "Patch", extensions: ["patch", "diff"] }],
  });
  if (!dest) return;
  try {
    await savePatches(repo.repoPath, oids, dest);
    toastStore.success(i18n.t.patchSaved(dest.split(/[\\/]/).pop() ?? dest));
  } catch (e) {
    toastStore.error(errorMessage(e));
  }
}

/** A file name from a commit subject: "feat: add x" → "feat-add-x". */
export function patchName(subject: string): string {
  const slug = subject
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 50)
    .replace(/-+$/, "");
  return slug || "changes";
}
