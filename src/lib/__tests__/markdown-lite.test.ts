import { describe, it, expect } from "vitest";
import { parseInline, parseMarkdown } from "$lib/utils/markdown-lite";

describe("markdown-lite", () => {
  it("parses inline styles", () => {
    expect(parseInline("a **b** `c` *d* e")).toEqual([
      { text: "a " },
      { text: "b", bold: true },
      { text: " " },
      { text: "c", code: true },
      { text: " " },
      { text: "d", italic: true },
      { text: " e" },
    ]);
  });

  it("keeps markup-looking text as plain text", () => {
    const blocks = parseMarkdown("<img src=x onerror=alert(1)>");
    expect(blocks).toEqual([{ kind: "paragraph", inlines: [{ text: "<img src=x onerror=alert(1)>" }] }]);
  });

  it("parses headings, lists, paragraphs and code", () => {
    const blocks = parseMarkdown(
      "## What\nThe commit\nadds a cache.\n\n- one\n  more\n- two\n1. first\n\n```ts\nconst a = 1;\n```",
    );
    expect(blocks.map((b) => b.kind)).toEqual(["heading", "paragraph", "list", "list", "code"]);
    expect(blocks[1]).toEqual({ kind: "paragraph", inlines: [{ text: "The commit adds a cache." }] });
    const list = blocks[2] as Extract<(typeof blocks)[number], { kind: "list" }>;
    expect(list.ordered).toBe(false);
    expect(list.items).toHaveLength(2);
    expect(list.items[0].map((i) => i.text).join("")).toBe("one more");
    expect((blocks[3] as { ordered: boolean }).ordered).toBe(true);
    expect(blocks[4]).toEqual({ kind: "code", text: "const a = 1;" });
  });
});
