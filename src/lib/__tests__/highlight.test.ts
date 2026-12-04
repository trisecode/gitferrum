import { describe, it, expect } from "vitest";
import { languageFor, highlightFile } from "$lib/utils/highlight";
import type { FileDiff, DiffLine } from "$lib/types";

const available = { typescript: 1, ts: 1, rust: 1, rs: 1, python: 1, py: 1, dockerfile: 1, make: 1, yaml: 1 };

describe("languageFor", () => {
  it("uses the extension when it is a language id", () => {
    expect(languageFor("src/main.rs", available)).toBe("rs");
    expect(languageFor("a/b/c.ts", available)).toBe("ts");
  });

  it("maps known aliases and file names", () => {
    expect(languageFor("ci.yml", available)).toBe("yaml");
    expect(languageFor("docker/Dockerfile", available)).toBe("dockerfile");
    expect(languageFor("Makefile", available)).toBe("make");
  });

  it("returns null for unknown or plain text files", () => {
    expect(languageFor("notes.txt", available)).toBeNull();
    expect(languageFor("LICENSE", available)).toBeNull();
    expect(languageFor("x.unknownext", available)).toBeNull();
  });
});

describe("highlightFile", () => {
  const line = (kind: DiffLine["kind"], content: string): DiffLine => ({
    kind,
    content,
    old_line_no: kind === "add" ? null : 1,
    new_line_no: kind === "remove" ? null : 1,
    no_eol: false,
  });

  it("returns tokens parallel to the hunk lines", async () => {
    const file: FileDiff = {
      path: "a.ts",
      old_path: null,
      status: "modified",
      is_binary: false,
      hunks: [
        {
          header: "@@ -1,2 +1,2 @@",
          lines: [line("context", "const a = 1;"), line("remove", "let b = 'x';"), line("add", "let b = \"y\";")],
        },
      ],
    };
    const result = await highlightFile(file);
    expect(result).not.toBeNull();
    expect(result![0]).toHaveLength(3);
    for (const [i, tokens] of result![0].entries()) {
      const text = tokens.map((t) => t.content).join("");
      expect(text).toBe(file.hunks[0].lines[i].content);
    }
    expect(result![0][0].some((t) => t.color)).toBe(true);
  }, 20000);

  it("skips binary files", async () => {
    const file: FileDiff = { path: "a.png", old_path: null, status: "modified", is_binary: true, hunks: [] };
    expect(await highlightFile(file)).toBeNull();
  });
});
