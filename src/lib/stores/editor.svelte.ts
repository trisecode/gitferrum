/** Unsaved edits of files the editor closed, by repository and path, so nothing typed is lost. */
export interface EditorDraft {
  content: string;
  /** Stamp of the file on disk the edit started from. */
  stamp: string;
}

const drafts = new Map<string, EditorDraft>();
const key = (repo: string, path: string) => `${repo}\0${path}`;

export const editorDrafts = {
  get: (repo: string, path: string) => drafts.get(key(repo, path)),
  set: (repo: string, path: string, d: EditorDraft) => void drafts.set(key(repo, path), d),
  delete: (repo: string, path: string) => void drafts.delete(key(repo, path)),
};
