import { test, expect } from "./helpers";

const lines = Array.from({ length: 20 }, (_, i) => `line ${i + 1}`);
const text = (ls: string[]) => ls.join("\n") + "\n";

test("stages a single hunk, then a single line", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", text(lines), "base");
  const changed = [...lines];
  changed[1] = "LINE 2";
  changed[17] = "LINE 18";
  repo.write("a.txt", text(changed));
  await openRepo(repo);

  await page.getByRole("button", { name: "a.txt" }).click();
  const hunks = page.locator("[data-hunk]");
  await expect(hunks).toHaveCount(2);

  // Whole first hunk.
  await hunks.first().getByRole("button", { name: "Stage hunk" }).click();
  await expect.poll(() => repo.git("diff", "--cached")).toContain("+LINE 2");
  expect(repo.git("diff", "--cached")).not.toContain("LINE 18");

  // Only the added line of the remaining hunk: line 18 ends up duplicated
  // in the index (old line kept, new one added).
  const remaining = page.locator("[data-hunk]");
  await expect(remaining).toHaveCount(1);
  await remaining.getByRole("button").filter({ hasText: "18" }).last().click();
  await remaining.getByRole("button", { name: "Stage 1 line" }).click();

  await expect.poll(() => repo.git("show", ":a.txt")).toContain("LINE 18");
  const index = repo.git("show", ":a.txt").split("\n");
  expect(index).toContain("line 18");
  expect(index).toContain("LINE 18");
  expect(index).toContain("LINE 2");
  // The working file is untouched.
  expect(repo.read("a.txt")).toBe(text(changed));
});
