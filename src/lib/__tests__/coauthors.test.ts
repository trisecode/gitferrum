import { describe, it, expect } from "vitest";
import { withCoAuthors, parseCoAuthor, coAuthorsIn, matchAuthors } from "$lib/utils/coauthors";

const ana = { name: "Ana", email: "ana@example.com" };
const luis = { name: "Luis Pérez", email: "luis@example.com" };

describe("co-authors", () => {
  it("adds trailers after a blank line", () => {
    expect(withCoAuthors("fix: thing\n", [ana])).toBe("fix: thing\n\nCo-authored-by: Ana <ana@example.com>");
    expect(withCoAuthors("fix: thing\n\nLonger body.", [ana, luis])).toBe(
      "fix: thing\n\nLonger body.\n\nCo-authored-by: Ana <ana@example.com>\nCo-authored-by: Luis Pérez <luis@example.com>",
    );
  });

  it("joins an existing trailer block and skips who is already credited", () => {
    const msg = "fix: thing\n\nRefs: #12\nCo-authored-by: Ana <ANA@example.com>";
    expect(withCoAuthors(msg, [ana, luis, luis])).toBe(`${msg}\nCo-authored-by: Luis Pérez <luis@example.com>`);
    expect(withCoAuthors(msg, [ana])).toBe(msg);
    // A one-line message is a subject, not trailers.
    expect(withCoAuthors("Refs: x", [ana])).toBe("Refs: x\n\nCo-authored-by: Ana <ana@example.com>");
    expect(withCoAuthors("x", [])).toBe("x");
  });

  it("parses what is typed by hand and finds credited emails", () => {
    expect(parseCoAuthor("Ana Gómez <ana@x.io>")).toEqual({ name: "Ana Gómez", email: "ana@x.io" });
    expect(parseCoAuthor("<ana@x.io>")).toEqual({ name: "ana@x.io", email: "ana@x.io" });
    expect(parseCoAuthor("Ana")).toBeNull();
    expect(parseCoAuthor("Ana <nope>")).toBeNull();
    expect([...coAuthorsIn("x\n\nco-authored-by: Ana <Ana@Example.com>")]).toEqual(["ana@example.com"]);
  });

  it("matches by name or email, leaving some out", () => {
    const all = [ana, luis, { name: "Me", email: "me@x.io" }];
    expect(matchAuthors(all, "", ["ME@x.io"])).toEqual([ana, luis]);
    expect(matchAuthors(all, "pér", [])).toEqual([luis]);
    expect(matchAuthors(all, "example", [], 1)).toEqual([ana]);
  });
});
