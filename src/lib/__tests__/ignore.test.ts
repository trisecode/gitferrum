import { describe, it, expect } from "vitest";
import { escapeIgnore, ignoreChoices } from "$lib/utils/ignore";

describe("ignore patterns", () => {
  it("escapes what .gitignore would read as a pattern", () => {
    expect(escapeIgnore("a.txt")).toBe("a.txt");
    expect(escapeIgnore("#notes")).toBe("\\#notes");
    expect(escapeIgnore("!x[1]*?.md")).toBe("\\!x\\[1\\]\\*\\?.md");
    expect(escapeIgnore("back\\slash")).toBe("back\\\\slash");
    expect(escapeIgnore("trailing  ")).toBe("trailing\\ \\ ");
    expect(escapeIgnore("mid dle")).toBe("mid dle");
  });

  it("offers the file, its extension and its folder", () => {
    expect(ignoreChoices("logs/debug.log")).toEqual([
      { kind: "file", pattern: "/logs/debug.log" },
      { kind: "extension", pattern: "*.log", ext: "log" },
      { kind: "folder", pattern: "/logs/", folder: "logs" },
    ]);
    expect(ignoreChoices(".env")).toEqual([{ kind: "file", pattern: "/.env" }]);
    expect(ignoreChoices("Makefile")).toEqual([{ kind: "file", pattern: "/Makefile" }]);
    expect(ignoreChoices("a/b/c.tar.gz").map((c) => c.pattern)).toEqual(["/a/b/c.tar.gz", "*.gz", "/a/b/"]);
  });
});
