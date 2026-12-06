import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test, expect, commitRow } from "./helpers";
import { BRIDGE_URL } from "../playwright.config";

const git = (cwd: string, ...args: string[]) => execFileSync("git", args, { cwd, encoding: "utf8" }).trim();

let parent = "";
test.beforeEach(async ({ page, request }) => {
  parent = realpathSync(mkdtempSync(join(tmpdir(), "gitferrum-e2e-init-")));
  await request.post(`${BRIDGE_URL}/reset`);
  await page.goto("/");
});
test.afterEach(() => rmSync(parent, { recursive: true, force: true }));

test("creates an empty repository and makes its first commit", async ({ page }) => {
  await page.locator("[data-welcome-init]").click();
  const dialog = page.getByRole("dialog", { name: "New Repository" });
  await dialog.getByLabel("Folder").fill(parent);
  await dialog.getByLabel("Name").fill("a/b");
  await expect(dialog.locator("[data-init-create]")).toBeDisabled();
  await dialog.getByLabel("Name").fill("fresh");
  await expect(dialog.locator("[data-init-target]")).toContainText(join(parent, "fresh"));
  await dialog.getByLabel("First branch").fill("trunk");
  await dialog.locator("[data-init-readme]").uncheck();
  await dialog.locator("[data-init-create]").click();

  await expect(page.getByText("Created fresh")).toBeVisible();
  await expect(dialog).toHaveCount(0);
  const dir = join(parent, "fresh");
  expect(git(dir, "symbolic-ref", "--short", "HEAD")).toBe("trunk");
  expect(existsSync(join(dir, "README.md"))).toBe(false);
  await expect(page.locator("[data-graph-empty]")).toHaveText(/No commits yet/);

  // An empty repository works: its first commit is made from the app.
  git(dir, "config", "user.name", "E2E User");
  git(dir, "config", "user.email", "e2e@example.com");
  git(dir, "config", "commit.gpgsign", "false");
  // The watcher needs a moment before it reports changes: write until seen.
  let n = 0;
  await expect(async () => {
    writeFileSync(join(dir, "hello.txt"), `hi ${n++}\n`);
    await expect(page.getByRole("button", { name: "hello.txt" })).toBeVisible({ timeout: 2_000 });
  }).toPass({ timeout: 15_000 });
  await page.getByRole("button", { name: "Select all" }).click();
  await page.getByPlaceholder("Commit message...").fill("first");
  await page.getByRole("button", { name: "Commit", exact: true }).click();
  await expect(commitRow(page, "first")).toBeVisible();
  expect(git(dir, "log", "--format=%s")).toBe("first");
});

test("makes an existing folder a repository, with a README in the first commit", async ({ page }) => {
  // The first commit takes the name and email set for git on this machine.
  let identity = "";
  try {
    identity = git(parent, "config", "--global", "user.email");
  } catch {}
  test.skip(!identity, "no git identity on this machine");

  const dir = join(parent, "existing");
  mkdirSync(dir);
  writeFileSync(join(dir, "notes.txt"), "kept\n");
  await page.keyboard.press("ControlOrMeta+k");
  await page.getByPlaceholder("Type a command, branch or commit SHA…").fill("New Repository");
  await page.keyboard.press("Enter");
  const dialog = page.getByRole("dialog", { name: "New Repository" });
  await dialog.getByLabel("Folder").fill(dir);
  await dialog.getByLabel("First branch").press("Enter");

  await expect(commitRow(page, "Initial commit")).toBeVisible();
  expect(readFileSync(join(dir, "README.md"), "utf8")).toBe("# existing\n");
  // Other files are left for the user to commit.
  await expect(page.getByRole("button", { name: "notes.txt" })).toBeVisible();

  // Again in the same folder: refused, and the dialog keeps what was typed.
  await page.locator("[data-sidebar-init]").click();
  await dialog.getByLabel("Folder").fill(dir);
  await dialog.locator("[data-init-create]").click();
  await expect(page.getByText("This folder is a repository already")).toBeVisible();
  await expect(dialog).toBeVisible();
});
