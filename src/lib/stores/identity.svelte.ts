import type { Identity, SavedProfile } from "$lib/types";
import { applyProfile, clearProfile, getIdentity, listRemotes } from "$lib/services/git";
import { activeProfile, parseProfiles, suggestProfile, toProfile } from "$lib/utils/profiles";

const PROFILES_KEY = "gitferrum-profiles";
const DISMISSED_KEY = "gitferrum-profile-dismissed";

function loadDismissed(): Record<string, string> {
  try {
    const v = JSON.parse(localStorage.getItem(DISMISSED_KEY) ?? "{}");
    return v && typeof v === "object" ? v : {};
  } catch {
    return {};
  }
}

/**
 * Who commits in the active repository, and the saved profiles. Profiles
 * hold no secrets: only names, e-mails and key ids / paths, which git
 * config keeps in plain text anyway.
 */
class IdentityStore {
  profiles = $state<SavedProfile[]>(parseProfiles(localStorage.getItem(PROFILES_KEY)));
  /** Identity in effect for `repoPath` (local config over global). */
  identity = $state<Identity | null>(null);
  repoPath = $state<string | null>(null);
  /** Profile whose remote patterns match the repository, when not in use yet. */
  suggestion = $state<SavedProfile | null>(null);
  /** repoPath → profile id the user said no to. */
  private dismissed = loadDismissed();
  private loadSeq = 0;

  current = $derived(activeProfile(this.profiles, this.identity));
  /** Whether new commits are signed unless the user says otherwise. */
  signCommits = $derived(this.identity?.sign_commits ?? false);
  signTags = $derived(this.identity?.sign_tags ?? false);
  /** The repository overrides the global identity. */
  isLocal = $derived((this.identity?.local_keys.length ?? 0) > 0);

  async load(repoPath: string | null) {
    const seq = ++this.loadSeq;
    try {
      const identity = await getIdentity(repoPath);
      const remotes = repoPath ? await listRemotes(repoPath).catch(() => []) : [];
      if (seq !== this.loadSeq) return;
      this.repoPath = repoPath;
      this.identity = identity;
      const urls = remotes.flatMap((r) => [r.fetch_url, r.push_url].filter(Boolean) as string[]);
      const match = suggestProfile(this.profiles, urls);
      this.suggestion =
        match && repoPath && match.id !== this.current?.id && this.dismissed[repoPath] !== match.id ? match : null;
    } catch {
      if (seq === this.loadSeq) {
        this.identity = null;
        this.suggestion = null;
      }
    }
  }

  reload() {
    return this.load(this.repoPath);
  }

  /** Writes a profile to the active repository, or globally. */
  async apply(profile: SavedProfile, scope: "repo" | "global") {
    const target = scope === "repo" ? this.repoPath : null;
    if (scope === "repo" && !target) throw new Error("No repository open");
    await applyProfile(target, toProfile(profile));
    this.suggestion = null;
    await this.reload();
  }

  /** Drops the repository's own identity so the global one applies. */
  async clearLocal() {
    if (!this.repoPath) return;
    await clearProfile(this.repoPath);
    await this.reload();
  }

  dismissSuggestion() {
    if (!this.repoPath || !this.suggestion) return;
    this.dismissed[this.repoPath] = this.suggestion.id;
    localStorage.setItem(DISMISSED_KEY, JSON.stringify(this.dismissed));
    this.suggestion = null;
  }

  saveProfiles(profiles: SavedProfile[]) {
    this.profiles = profiles;
    localStorage.setItem(PROFILES_KEY, JSON.stringify(profiles));
  }
}

export const identityStore = new IdentityStore();
