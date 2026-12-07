/** Named groups of repositories, opened and looked over together. */
export interface Workspace {
  id: string;
  name: string;
  paths: string[];
}

const KEY = "gitferrum-workspaces";

function load(): { list: Workspace[]; selected: string | null } {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? "null");
    if (raw && Array.isArray(raw.list)) {
      const list = (raw.list as Workspace[]).filter((w) => w && typeof w.id === "string" && Array.isArray(w.paths));
      const selected = list.some((w) => w.id === raw.selected) ? raw.selected : null;
      return { list, selected };
    }
  } catch {
    // Unreadable: start over.
  }
  return { list: [], selected: null };
}

class WorkspaceStore {
  list = $state<Workspace[]>([]);
  /** Shown in the Launchpad; null for the repositories open now. */
  selected = $state<string | null>(null);

  constructor() {
    const saved = load();
    this.list = saved.list;
    this.selected = saved.selected;
  }

  get current(): Workspace | null {
    return this.list.find((w) => w.id === this.selected) ?? null;
  }

  private save() {
    localStorage.setItem(KEY, JSON.stringify({ list: this.list, selected: this.selected }));
  }

  select(id: string | null) {
    this.selected = id;
    this.save();
  }

  create(name: string, paths: string[]): Workspace {
    const w = { id: crypto.randomUUID(), name: name.trim(), paths: [...new Set(paths)] };
    this.list = [...this.list, w];
    this.selected = w.id;
    this.save();
    return w;
  }

  rename(id: string, name: string) {
    this.list = this.list.map((w) => (w.id === id ? { ...w, name: name.trim() } : w));
    this.save();
  }

  remove(id: string) {
    this.list = this.list.filter((w) => w.id !== id);
    if (this.selected === id) this.selected = null;
    this.save();
  }

  addRepo(id: string, path: string) {
    this.list = this.list.map((w) => (w.id === id && !w.paths.includes(path) ? { ...w, paths: [...w.paths, path] } : w));
    this.save();
  }

  removeRepo(id: string, path: string) {
    this.list = this.list.map((w) => (w.id === id ? { ...w, paths: w.paths.filter((p) => p !== path) } : w));
    this.save();
  }
}

export const workspaceStore = new WorkspaceStore();
