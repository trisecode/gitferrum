import { test, expect } from "./helpers";

test("credits co-authors picked from the repository's authors or typed", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "1\n", "mine");
  repo.write("b.txt", "b\n");
  repo.git("add", "b.txt");
  repo.git("-c", "user.name=Ana Gómez", "-c", "user.email=ana@example.com", "commit", "-q", "-m", "hers\n\nCo-authored-by: Luis <luis@example.com>");
  repo.write("c.txt", "c\n");
  repo.git("add", "c.txt");
  await openRepo(repo);

  await page.locator("[data-commit-message]").fill("feat: pair work");
  await page.locator("[data-coauthors-open]").click();
  const popover = page.locator("[data-coauthors-popover]");
  // Authors and co-authors of the history, but not me.
  await expect(popover.locator("[data-coauthor-option]")).toHaveCount(2);
  await expect(popover.locator("[data-coauthor-option='e2e@example.com']")).toHaveCount(0);
  await page.locator("[data-coauthors-search]").fill("góm");
  await page.keyboard.press("Enter");
  await page.locator("[data-coauthors-search]").fill("Eva Ruiz <eva@example.com>");
  await expect(popover.locator("[data-coauthor-option]")).toHaveText("Add Eva Ruiz <eva@example.com>");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Escape");
  await expect(popover).toHaveCount(0);

  await expect(page.locator("[data-coauthor]")).toHaveCount(2);
  await expect(page.locator("[data-coauthors-open]")).toHaveText("2 co-authors");
  // Removing one leaves the other.
  await page.locator("[data-coauthors-open]").click();
  await page.locator("[data-coauthors-search]").fill("luis");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Remove Luis" }).click();

  await page.getByRole("button", { name: "Commit", exact: true }).click();
  await expect(page.getByText("Commit created")).toBeVisible();
  expect(repo.git("log", "-1", "--format=%B")).toBe(
    "feat: pair work\n\nCo-authored-by: Ana Gómez <ana@example.com>\nCo-authored-by: Eva Ruiz <eva@example.com>",
  );
  // Cleared for the next commit.
  await expect(page.locator("[data-coauthor]")).toHaveCount(0);
  await expect(page.locator("[data-coauthors-open]")).toHaveText("Co-authors");
});
