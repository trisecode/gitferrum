/**
 * Fuzzy matching for the command palette: every query character must appear
 * in order. Matches at word starts and in runs score higher, so "nb" ranks
 * "New branch" above "Unblock".
 */
export interface FuzzyMatch {
  score: number;
  /** Indices of matched characters in the text, for highlighting. */
  indices: number[];
}

const WORD_BREAK = /[\s/_\-.:]/;

export function fuzzyMatch(query: string, text: string): FuzzyMatch | null {
  const q = query.trim().toLowerCase();
  if (!q) return { score: 0, indices: [] };
  const t = text.toLowerCase();

  // A substring at a word start is the strongest signal; mid-word it still
  // beats a scattered match, but not an acronym ("nb" → "New branch").
  const sub = t.indexOf(q);
  if (sub >= 0) {
    const atStart = sub === 0 || WORD_BREAK.test(t[sub - 1]);
    return {
      score: (atStart ? 1000 : 300) - sub - (t.length - q.length) * 0.5,
      indices: Array.from({ length: q.length }, (_, i) => sub + i),
    };
  }

  const indices: number[] = [];
  let score = 0;
  let ti = 0;
  let prev = -2;
  for (const ch of q) {
    if (ch === " ") continue;
    const found = t.indexOf(ch, ti);
    if (found < 0) return null;
    const atWordStart = found === 0 || WORD_BREAK.test(t[found - 1]);
    score += atWordStart ? 15 : 1;
    if (found === prev + 1) score += 10;
    score -= Math.min(found - ti, 10) * 0.5;
    indices.push(found);
    prev = found;
    ti = found + 1;
  }
  const acronym = indices.every((i) => i === 0 || WORD_BREAK.test(t[i - 1]));
  return { score: score + (acronym ? 500 : 0), indices };
}

/** Items matching `query`, best first; ties keep their original order. */
export function fuzzyFilter<T>(items: T[], query: string, text: (item: T) => string): { item: T; match: FuzzyMatch }[] {
  const out: { item: T; match: FuzzyMatch; i: number }[] = [];
  items.forEach((item, i) => {
    const match = fuzzyMatch(query, text(item));
    if (match) out.push({ item, match, i });
  });
  if (query.trim()) out.sort((a, b) => b.match.score - a.match.score || a.i - b.i);
  return out.map(({ item, match }) => ({ item, match }));
}
