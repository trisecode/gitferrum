import type { ReviewFinding } from "$lib/types";
import type { CoAuthor } from "$lib/utils/coauthors";

/** The last review of a repository's changes, and what they were then. */
export interface ChangesReview {
  findings: ReviewFinding[];
  /** The changed files moved on since. */
  stale: boolean;
  /** The list of changes the review saw. */
  signature: string;
}

// Kept outside the Changes panel, which is unmounted while a diff is
// open: what it holds must survive opening a file and coming back.

/** Reviews by repository path. */
export const reviews = $state<Record<string, ChangesReview>>({});

/** Commit messages being written, by repository path. */
export const commitDrafts = $state<Record<string, string>>({});

/** Co-authors picked for the next commit, by repository path. */
export const coAuthorDrafts = $state<Record<string, CoAuthor[]>>({});
