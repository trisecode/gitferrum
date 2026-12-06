import { test, expect } from "./helpers";

test("code: finds the commits that added or removed a text and highlights it", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.rs", "fn main() {}\n", "base");
  repo.commit("a.rs", "fn main() {}\nfn parse_Config() {}\n", "add parser");
  repo.commit("a.rs", "fn main() {}\nfn parse_Config() { todo!() }\n", "edit body");
  repo.commit("b.rs", "// unrelated\n", "unrelated");
  await openRepo(repo);

  await page.getByTitle(/^Search commits/).click();
  const box = page.getByRole("textbox", { name: "Search commits" });
  await box.fill("code:PARSE_config");

  // Only where the text came in: "edit body" keeps it, so it is no match.
  await expect(page.getByText("1 of 1")).toBeVisible();
  await expect(page.locator("aside").getByText("add parser", { exact: true })).toBeVisible();
  const hit = page.locator("aside .search-hit");
  await expect(hit).toHaveCount(1);
  await expect(hit).toHaveText("parse_Config");

  // Another search: no code highlight left behind.
  await box.fill("unrelated");
  await expect(page.getByText("1 of 1")).toBeVisible();
  await expect(page.locator("aside .search-hit")).toHaveCount(0);
});
