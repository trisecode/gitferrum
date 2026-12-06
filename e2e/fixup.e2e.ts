import { test, expect, commitRow } from "./helpers";

test("fixes up an older commit with the staged changes", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a\n", "base");
  repo.commit("b.txt", "b\n", "add b");
  repo.commit("c.txt", "c\n", "add c");
  repo.write("b.txt", "b fixed\n");
  repo.git("add", "b.txt");
  // Unstaged work stays where it is.
  repo.write("c.txt", "c changed\n");
  await openRepo(repo);

  await commitRow(page, "add b").click({ button: "right" });
  await page.getByRole("button", { name: "Fix up with staged changes…" }).click();
  const dialog = page.getByRole("dialog", { name: "Fix up a commit" });
  await expect(dialog).toContainText("add b");
  await expect(dialog).toContainText("b.txt");
  await dialog.locator("[data-fixup-now]").click();

  await expect(page.getByText("Fix folded into its commit")).toBeVisible();
  expect(repo.log()).toEqual(["add c", "add b", "base"]);
  expect(repo.git("show", "HEAD~1:b.txt")).toBe("b fixed");
  expect(repo.git("status", "--porcelain")).toBe("M c.txt");

  // Nothing staged any more: not offered.
  await commitRow(page, "base").click({ button: "right" });
  await expect(page.getByRole("button", { name: "Interactive rebase from here…" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Fix up with staged changes…" })).toHaveCount(0);
});

test("creates fixup commits and applies them later from the banner", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a\n", "base");
  repo.commit("b.txt", "b\n", "add b");
  repo.commit("c.txt", "c\n", "add c");
  // One made on the command line.
  repo.write("a.txt", "a fixed\n");
  repo.git("add", "a.txt");
  repo.git("commit", "-q", "--fixup=HEAD~2");
  repo.write("b.txt", "b fixed\n");
  repo.git("add", "b.txt");
  await openRepo(repo);
  const banner = page.locator("[data-fixups-banner]");
  await expect(banner).toContainText("1 fixup commit waiting to be folded in");

  await commitRow(page, "add b").click({ button: "right" });
  await page.getByRole("button", { name: "Fix up with staged changes…" }).click();
  await page.getByRole("dialog", { name: "Fix up a commit" }).locator("[data-fixup-later]").click();
  await expect(page.getByText("Fixup commit created")).toBeVisible();
  await expect(commitRow(page, "fixup! add b")).toBeVisible();
  await expect(banner).toContainText("2 fixup commits waiting to be folded in");
  await banner.locator("[data-fixups-apply]").click();

  await expect(page.getByText("2 fixes folded into their commits")).toBeVisible();
  await expect(banner).toHaveCount(0);
  expect(repo.log()).toEqual(["add c", "add b", "base"]);
  expect(repo.git("show", "HEAD~2:a.txt")).toBe("a fixed");
  expect(repo.git("show", "HEAD~1:b.txt")).toBe("b fixed");
});

test("warns when the commit is already pushed", async ({ page, makeRepo, openRepo }) => {
  const origin = makeRepo();
  origin.commit("a.txt", "a\n", "base");
  const repo = makeRepo();
  repo.git("remote", "add", "origin", origin.path);
  repo.git("fetch", "-q", "origin");
  repo.git("reset", "-q", "--hard", "origin/main");
  repo.git("branch", "-q", "--set-upstream-to", "origin/main");
  repo.commit("b.txt", "b\n", "local");
  repo.write("a.txt", "a2\n");
  repo.git("add", "a.txt");
  await openRepo(repo);

  await commitRow(page, "base").click({ button: "right" });
  await page.getByRole("button", { name: "Fix up with staged changes…" }).click();
  const dialog = page.getByRole("dialog", { name: "Fix up a commit" });
  await expect(dialog.locator("[data-fixup-warning]")).toContainText("already pushed");
  await expect(dialog.locator("[data-fixup-now]")).toBeEnabled();
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(dialog).toHaveCount(0);
  expect(repo.log()).toEqual(["local", "base"]);
});
