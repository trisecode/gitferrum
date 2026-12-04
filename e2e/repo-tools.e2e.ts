import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, realpathSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test, expect, commitRow, Repo } from "./helpers";

test("creates a worktree, marks its branch, and removes it", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "base");
  const side = realpathSync(mkdtempSync(join(tmpdir(), "gitferrum-wt-")));
  const wtPath = join(side, "feature-wt");

  try {
    await openRepo(repo);
    await expect(page.locator("[data-worktree]")).toHaveCount(1);

    await page.getByRole("button", { name: "New worktree" }).first().click({ force: true });
    const dialog = page.getByRole("dialog", { name: "New worktree" });
    await dialog.getByLabel("Branch name").fill("feature/wt");
    await dialog.getByLabel("Folder").fill(wtPath);
    await dialog.getByLabel("Open it after creating").uncheck();
    await dialog.getByRole("button", { name: "Create" }).click();

    await expect(page.locator(`[data-worktree="${wtPath}"]`)).toBeVisible();
    expect(existsSync(join(wtPath, "a.txt"))).toBe(true);
    expect(repo.git("worktree", "list")).toContain("[feature/wt]");
    // The branch is in use over there.
    await expect(page.locator('[data-branch="feature/wt"] [data-in-worktree]')).toBeVisible();

    await page.locator(`[data-worktree="${wtPath}"]`).click({ button: "right" });
    await page.getByRole("button", { name: "Remove worktree" }).click();
    await page.getByRole("button", { name: "Delete" }).click();
    await expect(page.locator(`[data-worktree="${wtPath}"]`)).toHaveCount(0);
    expect(existsSync(wtPath)).toBe(false);
  } finally {
    rmSync(side, { recursive: true, force: true });
  }
});

test("the reflog finds a commit lost by a hard reset and recovers it", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "base");
  repo.commit("a.txt", "two\n", "precious work");
  const lost = repo.git("rev-parse", "HEAD");
  repo.git("reset", "-q", "--hard", "HEAD~1");

  await openRepo(repo);
  await expect(commitRow(page, "precious work")).toHaveCount(0);

  await page.getByRole("button", { name: "Reflog" }).click();
  const dialog = page.getByRole("dialog", { name: "Reflog" });
  const row = dialog.locator("[data-reflog]").filter({ hasText: "precious work" }).first();
  await expect(row).toContainText("lost");

  await row.hover();
  await row.getByRole("button", { name: "Create branch here" }).click();
  const create = page.getByRole("dialog", { name: "Create branch" });
  await create.getByLabel("New branch name").fill("rescued");
  await create.getByText("Check out after creating").click();
  await create.getByRole("button", { name: "Create" }).click();

  await expect.poll(() => repo.git("branch", "--list", "rescued")).not.toBe("");
  expect(repo.git("rev-parse", "rescued")).toBe(lost);
  await page.keyboard.press("Escape");
  await expect(commitRow(page, "precious work")).toBeVisible();
});

test("bisect narrows down to the first bad commit", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  for (let i = 1; i <= 8; i++) repo.commit("a.txt", i >= 6 ? `${i} bug\n` : `${i}\n`, `c${i}`);

  await openRepo(repo);
  await commitRow(page, "c1").click({ button: "right" });
  await page.getByRole("button", { name: "Bisect: this commit is good, HEAD is bad" }).click();

  const banner = page.locator("[data-bisect]");
  await expect(banner).toContainText("Testing");
  await expect(commitRow(page, "c1").locator('[data-bisect-mark="good"]')).toBeVisible();
  await expect(commitRow(page, "c8").locator('[data-bisect-mark="bad"]')).toBeVisible();

  for (let step = 0; step < 6; step++) {
    if (await banner.locator("[data-bisect-culprit]").count()) break;
    const before = repo.git("rev-parse", "HEAD");
    const term = repo.read("a.txt").includes("bug") ? "Bad" : "Good";
    await banner.getByRole("button", { name: term, exact: true }).click();
    await expect
      .poll(() => (repo.git("rev-parse", "HEAD") !== before || banner.locator("[data-bisect-culprit]").count()))
      .toBeTruthy();
  }
  await expect(banner.locator("[data-bisect-culprit]")).toContainText("c6");

  await banner.getByRole("button", { name: "Stop bisect" }).click();
  await expect(banner).toHaveCount(0);
  expect(repo.head()).toBe("main");
});

test("lists submodules and updates one that was not cloned", async ({ page, makeRepo, openRepo }) => {
  const lib = makeRepo();
  lib.commit("lib.txt", "lib\n", "lib v1");
  const parent = makeRepo();
  parent.commit("a.txt", "one\n", "base");
  parent.git("-c", "protocol.file.allow=always", "submodule", "add", "-q", lib.path, "vendor/lib");
  parent.git("commit", "-q", "-m", "add lib");

  // A fresh clone has the submodule recorded but not cloned.
  const clone = new Repo();
  try {
    rmSync(clone.path, { recursive: true, force: true });
    execFileSync("git", ["clone", "-q", parent.path, clone.path]);

    await openRepo(clone);
    const row = page.locator('[data-submodule="vendor/lib"]');
    await expect(row).toHaveAttribute("data-status", "uninitialized");
    await row.hover();
    await row.getByRole("button", { name: "Update" }).click();
    await expect(row).toHaveAttribute("data-status", "ok");
    expect(existsSync(join(clone.path, "vendor/lib/lib.txt"))).toBe(true);
  } finally {
    clone.remove();
  }
});
