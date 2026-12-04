import type { FileDiff } from "$lib/types";
import type { HighlighterCore } from "shiki/core";

/** A run of text with one color. */
export interface Token {
  content: string;
  color?: string;
}

/** Tokens per hunk, per line — parallel to `file.hunks[h].lines[l]`. */
export type HighlightedFile = Token[][][];

/** Shiki theme per app theme. */
const THEMES = { dark: "github-dark-default", light: "github-light-default" } as const;
export type HighlightTheme = keyof typeof THEMES;
/** Lines longer than this (minified code) are not tokenized. */
const MAX_LINE_LENGTH = 1000;
/** Files with more diff lines than this are shown without colors. */
const MAX_LINES = 5000;

/** Extensions and file names whose language id is not the extension itself. */
const LANGUAGE_BY_EXTENSION: Record<string, string> = {
  mjs: "javascript",
  cjs: "javascript",
  mts: "typescript",
  cts: "typescript",
  h: "c",
  hh: "cpp",
  hpp: "cpp",
  cc: "cpp",
  cxx: "cpp",
  kt: "kotlin",
  kts: "kotlin",
  gradle: "groovy",
  yml: "yaml",
  htm: "html",
  svg: "xml",
  plist: "xml",
  csproj: "xml",
  lock: "toml",
  zsh: "bash",
  sh: "bash",
  ps1: "powershell",
  pyi: "python",
  rake: "ruby",
  gemspec: "ruby",
  m: "objective-c",
  mm: "objective-cpp",
  ex: "elixir",
  exs: "elixir",
  hs: "haskell",
  tf: "hcl",
  mdx: "mdx",
  txt: "",
};

const LANGUAGE_BY_FILENAME: Record<string, string> = {
  dockerfile: "dockerfile",
  makefile: "make",
  gemfile: "ruby",
  rakefile: "ruby",
  podfile: "ruby",
  ".gitignore": "",
  ".env": "dotenv",
  "cmakelists.txt": "cmake",
};

let highlighter: Promise<HighlighterCore> | null = null;
let languages: Record<string, unknown> | null = null;

async function loadLanguages(): Promise<Record<string, unknown>> {
  // Lazy: the language registry (and each grammar) is its own chunk.
  languages ??= (await import("shiki/langs")).bundledLanguages;
  return languages;
}

function getHighlighter(): Promise<HighlighterCore> {
  highlighter ??= (async () => {
    const [{ createHighlighterCore }, { createJavaScriptRegexEngine }] = await Promise.all([
      import("shiki/core"),
      import("shiki/engine/javascript"),
    ]);
    return createHighlighterCore({
      themes: [import("shiki/themes/github-dark-default.mjs"), import("shiki/themes/github-light-default.mjs")],
      langs: [],
      // Pure-JS regex engine: no WebAssembly, which the app's CSP forbids.
      engine: createJavaScriptRegexEngine({ forgiving: true }),
    });
  })();
  return highlighter;
}

/** Shiki language id for a path, or null when it is unknown / plain text. */
export function languageFor(path: string, available: Record<string, unknown>): string | null {
  const name = path.split("/").pop()?.toLowerCase() ?? "";
  if (name in LANGUAGE_BY_FILENAME) return LANGUAGE_BY_FILENAME[name] || null;
  if (name.startsWith("dockerfile")) return "dockerfile";

  const dot = name.lastIndexOf(".");
  if (dot < 0) return null;
  const ext = name.slice(dot + 1);
  if (ext in LANGUAGE_BY_EXTENSION) return LANGUAGE_BY_EXTENSION[ext] || null;
  return ext in available ? ext : null;
}

const caches: Record<HighlightTheme, WeakMap<FileDiff, Promise<HighlightedFile | null>>> = {
  dark: new WeakMap(),
  light: new WeakMap(),
};

/**
 * Syntax-highlight a file diff. Each hunk's old side (context + removals) and
 * new side (context + additions) are tokenized as blocks, so multi-line
 * strings and comments inside a hunk get the right colors. Returns null when
 * the file is not highlightable (unknown language, too large, binary).
 */
export function highlightFile(file: FileDiff, theme: HighlightTheme = "dark"): Promise<HighlightedFile | null> {
  const cache = caches[theme];
  let result = cache.get(file);
  if (!result) {
    result = doHighlight(file, theme).catch(() => null);
    cache.set(file, result);
  }
  return result;
}

async function doHighlight(file: FileDiff, theme: HighlightTheme): Promise<HighlightedFile | null> {
  if (file.is_binary || file.hunks.length === 0) return null;
  let total = 0;
  for (const h of file.hunks) total += h.lines.length;
  if (total > MAX_LINES) return null;

  const available = await loadLanguages();
  const lang = languageFor(file.path, available);
  if (!lang || !(lang in available)) return null;

  const hl = await getHighlighter();
  if (!hl.getLoadedLanguages().includes(lang)) {
    await hl.loadLanguage(available[lang] as Parameters<HighlighterCore["loadLanguage"]>[0]);
  }

  const tokenize = (lines: string[]): Token[][] =>
    hl
      .codeToTokensBase(lines.join("\n"), {
        lang,
        theme: THEMES[theme],
        tokenizeMaxLineLength: MAX_LINE_LENGTH,
      })
      .map((line) => line.map((t) => ({ content: t.content, color: t.color })));

  return file.hunks.map((hunk) => {
    const strip = (s: string) => (s.endsWith("\r") ? s.slice(0, -1) : s);
    const oldSide = hunk.lines.filter((l) => l.kind !== "add").map((l) => strip(l.content));
    const newSide = hunk.lines.filter((l) => l.kind !== "remove").map((l) => strip(l.content));
    const oldTokens = tokenize(oldSide);
    const newTokens = tokenize(newSide);

    let o = 0;
    let n = 0;
    return hunk.lines.map((line) => {
      if (line.kind === "add") return newTokens[n++] ?? [];
      if (line.kind === "remove") return oldTokens[o++] ?? [];
      o++;
      return newTokens[n++] ?? [];
    });
  });
}
