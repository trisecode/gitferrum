import type { TrackerAccount, TrackerKind } from "$lib/types";

/** A connected tracker account. Its token is in the system keychain, not here. */
export interface ConnectedTracker extends TrackerAccount {
  /** The user's name on the service. */
  name: string;
}

const KEY = "gitferrum-trackers";
const KINDS: TrackerKind[] = ["jira", "linear", "azure"];

function load(): ConnectedTracker[] {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? "[]");
    if (Array.isArray(raw)) {
      return raw.filter((a) => a && KINDS.includes(a.kind) && typeof a.site === "string" && typeof a.username === "string");
    }
  } catch {
    // Unreadable: none connected.
  }
  return [];
}

export const sameAccount = (a: TrackerAccount, b: TrackerAccount) => a.kind === b.kind && a.site === b.site && a.username === b.username;

class TrackerStore {
  accounts = $state<ConnectedTracker[]>(load());

  add(account: ConnectedTracker) {
    this.accounts = [...this.accounts.filter((a) => !sameAccount(a, account)), account];
    this.save();
  }

  remove(account: TrackerAccount) {
    this.accounts = this.accounts.filter((a) => !sameAccount(a, account));
    this.save();
  }

  private save() {
    localStorage.setItem(KEY, JSON.stringify(this.accounts));
  }
}

export const trackerStore = new TrackerStore();
