import { aiCommitMessage, aiExplainCommit, aiResolveConflict, aiTest, type ProviderSpec } from "$lib/services/git";
import type { BlockProposal } from "$lib/types";
import { aiStore, CLIS } from "$lib/stores/ai.svelte";
import { uiStore } from "$lib/stores/ui.svelte";
import { i18n } from "$lib/stores/i18n.svelte";
import { errorMessage } from "$lib/services/network";

/** Error codes from the AI commands ("code: detail"). */
const AI_CODES = [
  "ai-key-required",
  "ai-auth",
  "ai-nothing-staged",
  "ai-diff-too-large",
  "ai-diff-large",
  "ai-cli-timeout",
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
    case "ai-cli-timeout": {
      // detail: "<kind>:<seconds>"
      const [kind, secs] = detail.split(":");
      const cli = CLIS[kind as keyof typeof CLIS];
      return t.aiCliTimeout(cli?.name ?? kind, Number(secs) || 0, cli?.login ?? "");
    }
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

/** About how many tokens a text of `bytes` takes (≈ 4 bytes a token). */
export function estimateTokens(bytes: number): number {
  return Math.round(bytes / 4);
}

/** Ask whether to send a large diff; false when the user declines. */
function confirmLarge(bytes: number): Promise<boolean> {
  const t = i18n.t;
  return new Promise((resolve) => {
    uiStore.confirmAction = {
      title: t.aiLargeTitle,
      message: t.aiLargeMessage(Math.round(bytes / 1024), estimateTokens(bytes), aiStore.label()),
      confirmLabel: t.aiLargeSend,
      run: async () => resolve(true),
      cancel: () => resolve(false),
    };
  });
}

/**
 * Run a request; if the backend says the input is large, ask the user
 * and, on yes, run it again allowing it. A no rejects as cancelled.
 */
async function withSizeCheck<T>(run: (allowLarge: boolean) => Promise<T>): Promise<T> {
  try {
    return await run(false);
  } catch (e) {
    const { code, detail } = parseAiError(e);
    if (code !== "ai-diff-large") throw e;
    if (!(await confirmLarge(Number(detail) || 0))) throw new Error("cancelled: large diff");
    return run(true);
  }
}

/** The language for commit messages: a code, or null to follow the history. */
export function commitLanguage(): string | null {
  const l = aiStore.commitLanguage;
  if (l === "auto") return null;
  if (l === "app") return i18n.locale;
  return l;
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
  const language = commitLanguage();
  return withSizeCheck((allowLarge) =>
    aiStore.stream((id) => aiCommitMessage(repoPath, id, spec, hint, paths, language, allowLarge), onText, onId),
  );
}

export function explainCommit(
  repoPath: string,
  oid: string,
  onText: (text: string) => void,
  onId?: (id: string) => void,
): Promise<string> {
  const spec = activeSpec();
  return withSizeCheck((allowLarge) =>
    aiStore.stream((id) => aiExplainCommit(repoPath, oid, id, spec, i18n.locale, allowLarge), onText, onId),
  );
}

/** Proposals for conflict blocks of `path` (indices from 0); nothing is written. */
export function proposeConflictResolution(
  repoPath: string,
  path: string,
  blocks: number[],
  onId?: (id: string) => void,
): Promise<BlockProposal[]> {
  const spec = activeSpec();
  return withSizeCheck((allowLarge) =>
    aiStore.stream((id) => aiResolveConflict(repoPath, path, blocks, id, spec, i18n.locale, allowLarge), () => {}, onId),
  );
}

/** A tiny request to check a provider is set up. */
export function testProvider(spec: ProviderSpec, onId?: (id: string) => void): Promise<string> {
  return aiStore.stream((id) => aiTest(id, spec), () => {}, onId);
}
