import { aiCommitMessage, aiExplainCommit } from "$lib/services/git";
import { aiStore } from "$lib/stores/ai.svelte";
import { uiStore } from "$lib/stores/ui.svelte";
import { i18n } from "$lib/stores/i18n.svelte";
import { errorMessage } from "$lib/services/network";

/** Error codes from the AI commands ("code: detail"). */
const AI_CODES = [
  "ai-key-required",
  "ai-auth",
  "ai-nothing-staged",
  "ai-diff-too-large",
  "ai-refused",
  "ai-error",
  "no-credential-helper",
] as const;
export type AiErrorCode = (typeof AI_CODES)[number];

export function parseAiError(e: unknown): { code: AiErrorCode | null; detail: string } {
  const text = e instanceof Error ? e.message : String(e);
  const m = /^([a-z-]+): ([\s\S]*)$/.exec(text);
  if (m && (AI_CODES as readonly string[]).includes(m[1])) return { code: m[1] as AiErrorCode, detail: m[2] };
  return { code: null, detail: text };
}

export function isCancelled(e: unknown): boolean {
  return String(e instanceof Error ? e.message : e).startsWith("cancelled:");
}

/** A readable message; opens Settings → AI when the key is what's missing. */
export function aiErrorMessage(e: unknown): string {
  const { code, detail } = parseAiError(e);
  const t = i18n.t;
  switch (code) {
    case "ai-key-required":
      openAiSettings();
      return t.aiKeyRequired;
    case "ai-auth":
      openAiSettings();
      return `${t.aiKeyRejected}\n${detail}`;
    case "ai-nothing-staged":
      return t.aiNothingStaged;
    case "ai-diff-too-large":
      return t.aiDiffTooLarge(detail);
    case "ai-refused":
      return t.aiRefused;
    case "no-credential-helper":
      return t.aiNoCredentialHelper;
    case "ai-error":
      return `${t.aiFailed}: ${detail}`;
    default:
      return errorMessage(e);
  }
}

export function openAiSettings() {
  uiStore.settingsTab = "ai";
  uiStore.settingsOpen = true;
}

export function generateCommitMessage(
  repoPath: string,
  hint: string | null,
  onText: (text: string) => void,
  onId?: (id: string) => void,
): Promise<string> {
  return aiStore.stream((id) => aiCommitMessage(repoPath, id, aiStore.model, hint), onText, onId);
}

export function explainCommit(
  repoPath: string,
  oid: string,
  onText: (text: string) => void,
  onId?: (id: string) => void,
): Promise<string> {
  return aiStore.stream((id) => aiExplainCommit(repoPath, oid, id, aiStore.model, i18n.locale), onText, onId);
}
