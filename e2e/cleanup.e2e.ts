import { test, expect } from "./helpers";

test("lists merged and gone branches, deletes them and restores them", async ({ page, makeRepo, openRepo }) => {
  const origin = makeRepo();
  origin.commit("a.txt", "a\n", "base");
  origin.git("config", "receive.denyCurrentBranch", "ignore");
  const repo = makeRepo();
  repo.git("remote", "add", "origin", origin.path);
  repo.git("fetch", "-q", "origin");
  repo.git("reset", "-q", "--hard", "origin/main");
  repo.git("branch", "-q", "--set-upstream-to", "origin/main");

  // merged into main
  repo.git("switch", "-q", "-c", "done-work");
  repo.commit("d.txt", "d\n", "done work");
  repo.git("switch", "-q", "main");
  repo.git("merge", "-q", "--ff-only", "done-work");
  // pushed, then deleted on the server (as after a squash-merged PR)
  repo.git("switch", "-q", "-c", "squashed");
  repo.commit("s.txt", "s\n", "squashed work");
  repo.git("push", "-q", "-u", "origin", "squashed");
  origin.git("branch", "-D", "squashed");
  repo.git("fetch", "-q", "--prune");
  // still open
  repo.git("switch", "-q", "-c", "open", "main");
  repo.commit("o.txt", "o\n", "open work");
  repo.git("switch", "-q", "main");
  const squashedTip = repo.git("rev-parse", "squashed");
  await openRepo(repo);

  await page.locator("[data-cleanup-open]").click({ force: true });
  const dialog = page.getByRole("dialog", { name: "Clean up branches" });
  await expect(dialog.getByLabel("Merged into")).toHaveValue("main");
  await expect(dialog.locator("[data-cleanup-branch]")).toHaveCount(2);
  const done = dialog.locator("[data-cleanup-branch='done-work']");
  const squashed = dialog.locator("[data-cleanup-branch='squashed']");
  await expect(done).toContainText("merged");
  await expect(squashed).toContainText("remote gone");
  // Merged ones come chosen; a gone one may hold work, so it doesn't.
  await expect(done.locator("input")).toBeChecked();
  await expect(squashed.locator("input")).not.toBeChecked();
  await squashed.locator("input").check();
  await dialog.locator("[data-cleanup-delete]").click();

  await expect(dialog.locator("[data-cleanup-deleted]")).toContainText("Deleted 2 branches");
  await expect(dialog.locator("[data-cleanup-empty]")).toBeVisible();
  expect(repo.git("branch", "--format=%(refname:short)").split("\n").sort()).toEqual(["main", "open"]);

  // Restore puts them back as they were, tracking included.
  await dialog.locator("[data-cleanup-restore]").click();
  await expect(dialog.locator("[data-cleanup-branch]")).toHaveCount(2);
  expect(repo.git("rev-parse", "squashed")).toBe(squashedTip);
  expect(repo.git("config", "branch.squashed.merge")).toBe("refs/heads/squashed");
  await expect(page.locator("[data-branch='squashed']")).toBeVisible();
});
