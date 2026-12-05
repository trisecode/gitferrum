import { aiCommitMessage, aiExplainCommit, aiTest, type ProviderSpec } from "$lib/services/git";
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
  "ai-cli-missing",
  "ai-cli-failed",
  "ai-no-provider",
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

/** A readable message; opens Settings → AI when the setup is what's missing. */
export function aiErrorMessage(e: unknown, openSettings = true): string {
  const { code, detail } = parseAiError(e);
  const t = i18n.t;
  const setup = () => openSettings && openAiSettings();
  switch (code) {
    case "ai-key-required":
      setup();
      return t.aiKeyRequired;
    case "ai-auth":
      setup();
      return `${t.aiKeyRejected}\n${detail}`;
    case "ai-nothing-staged":
      return t.aiNothingStaged;
    case "ai-diff-too-large":
      return t.aiDiffTooLarge(detail);
    case "ai-refused":
      return t.aiRefused;
    case "ai-cli-missing":
      setup();
      return t.aiCliMissing(detail);
    case "ai-cli-failed":
      return `${t.aiCliFailed}\n${detail}`;
    case "ai-no-provider":
      setup();
      return t.aiNoProvider;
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

function activeSpec(): ProviderSpec {
  const spec = aiStore.spec();
  if (!spec) throw new Error("ai-no-provider: none");
  return spec;
}

/**
 * A message for what the commit will hold: the staged changes, plus
 * `paths` (files the commit stages first), which are not staged here.
 */
export function generateCommitMessage(
  repoPath: string,
  hint: string | null,
  paths: string[] | null,
  onText: (text: string) => void,
  onId?: (id: string) => void,
): Promise<string> {
  const spec = activeSpec();
  return aiStore.stream((id) => aiCommitMessage(repoPath, id, spec, hint, paths), onText, onId);
}

export function explainCommit(
  repoPath: string,
  oid: string,
  onText: (text: string) => void,
  onId?: (id: string) => void,
): Promise<string> {
  const spec = activeSpec();
  return aiStore.stream((id) => aiExplainCommit(repoPath, oid, id, spec, i18n.locale), onText, onId);
}

/** A tiny request to check a provider is set up. */
export function testProvider(spec: ProviderSpec, onId?: (id: string) => void): Promise<string> {
  return aiStore.stream((id) => aiTest(id, spec), () => {}, onId);
}
