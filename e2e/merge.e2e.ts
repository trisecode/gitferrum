import { test, expect, commitRow } from "./helpers";
import type { Repo } from "./helpers";

/** main and feature both change line 2 of a.txt. */
function conflictingBranches(repo: Repo) {
  repo.commit("a.txt", "line 1\nline 2\nline 3\n", "base");
  repo.git("switch", "-q", "-c", "feature");
  repo.commit("a.txt", "line 1\nline 2 from feature\nline 3\n", "feature change");
  repo.git("switch", "-q", "main");
  repo.commit("a.txt", "line 1\nline 2 from main\nline 3\n", "main change");
}

test("merges a branch, resolves the conflict in the editor and continues", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  conflictingBranches(repo);
  await openRepo(repo);

  await page.getByRole("button", { name: "Merge", exact: true }).click();
  await page.getByLabel("Merge from").selectOption("feature");
  await page.getByRole("button", { name: "Merge", exact: true }).last().click();

  // The conflict dialog lists the file; resolve it by hand.
  await expect(page.getByText("Merge Conflicts", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Resolve Manually" }).click();
  await expect(page.getByText("Merge in progress")).toBeVisible();

  // "Resolve Manually" opens the conflict editor on the first file.
  await expect(page.getByText("Resolve conflict", { exact: true })).toBeVisible();
  await expect(page.getByText("1 block left to resolve")).toBeVisible();
  // The editor widens the detail pane, but the commit list stays usable.
  await expect(commitRow(page, "main change")).toBeVisible();
  const message = commitRow(page, "main change").locator("span.flex-1");
  expect((await message.boundingBox())!.width).toBeGreaterThan(150);
  await expect(page.getByTitle(/^Push/)).toBeInViewport();
  await page.getByRole("button", { name: "Take all incoming" }).click();

  await expect(page.getByText("All conflicts resolved", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Continue" }).click();

  await expect(page.getByText("Merge in progress")).toHaveCount(0);
  await expect(commitRow(page, "Merge branch 'feature'")).toBeVisible();
  expect(repo.read("a.txt")).toBe("line 1\nline 2 from feature\nline 3\n");
  expect(repo.git("rev-list", "--parents", "-n1", "HEAD").split(" ")).toHaveLength(3);
  expect(repo.status()).toBe("");
});

test("aborts a conflicted merge", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  conflictingBranches(repo);
  await openRepo(repo);
  const before = repo.git("rev-parse", "HEAD");

  await page.getByRole("button", { name: "Merge", exact: true }).click();
  await page.getByLabel("Merge from").selectOption("feature");
  await page.getByRole("button", { name: "Merge", exact: true }).last().click();
  await expect(page.getByText("Merge Conflicts", { exact: true })).toBeVisible();
  // The dialog's own Abort (the banner has one too).
  await page.getByRole("button", { name: "Abort", exact: true }).last().click();

  await expect(page.getByText("Merge Conflicts", { exact: true })).toHaveCount(0);
  expect(repo.git("rev-parse", "HEAD")).toBe(before);
  expect(repo.status()).toBe("");
  expect(repo.read("a.txt")).toBe("line 1\nline 2 from main\nline 3\n");
});
