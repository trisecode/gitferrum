import { test, expect, commitRow } from "./helpers";

test("stages everything and commits, then undoes and redoes it", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "first commit");
  repo.write("a.txt", "one\ntwo\n");
  repo.write("b.txt", "new file\n");

  await openRepo(repo);
  await expect(page.getByRole("button", { name: "a.txt" })).toBeVisible();
  await expect(page.getByRole("button", { name: "b.txt" })).toBeVisible();

  await page.getByRole("button", { name: "Select all" }).click();
  await page.getByPlaceholder("Commit message...").fill("add b and change a");
  await page.getByRole("button", { name: "Commit", exact: true }).click();

  await expect(commitRow(page, "add b and change a")).toBeVisible();
  expect(repo.log()).toEqual(["add b and change a", "first commit"]);
  expect(repo.status()).toBe("");

  // Undo puts the changes back in the index; redo restores the commit.
  await page.getByRole("button", { name: /^Undo / }).click();
  await expect(commitRow(page, "add b and change a")).toHaveCount(0);
  expect(repo.log()).toEqual(["first commit"]);
  expect(repo.git("diff", "--cached", "--name-only")).toBe("a.txt\nb.txt");

  await page.getByRole("button", { name: /^Redo / }).click();
  await expect(commitRow(page, "add b and change a")).toBeVisible();
  expect(repo.log()).toEqual(["add b and change a", "first commit"]);
});

test("refreshes when files change on disk", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "first commit");
  await openRepo(repo);
  await expect(page.getByRole("button", { name: "later.txt" })).toHaveCount(0);

  // The file watcher (real backend) emits repo-changed through the bridge.
  repo.write("later.txt", "hello\n");
  await expect(page.getByRole("button", { name: "later.txt" })).toBeVisible();
});
