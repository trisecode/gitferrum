import { chmodSync } from "node:fs";
import { join } from "node:path";
import { test, expect } from "./helpers";
import type { Repo } from "./helpers";

function hook(repo: Repo, name: string, body: string) {
  const path = join(repo.path, ".git", "hooks", name);
  repo.write(join(".git", "hooks", name), `#!/bin/sh\n${body}\n`);
  chmodSync(path, 0o755);
}

test("shows all a failing hook printed and commits without hooks on request", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "1\n", "first");
  hook(repo, "pre-commit", "printf '\\033[31m✖ lint: 2 problems\\033[0m\\n'\necho 'a.txt:1 trailing space' >&2\nexit 1");
  repo.write("a.txt", "2 \n");
  repo.git("add", "a.txt");
  await openRepo(repo);

  await page.locator("[data-commit-message]").fill("feat: change");
  await page.getByRole("button", { name: "Commit", exact: true }).click();
  const dialog = page.locator("[data-hook-failure]");
  await expect(dialog).toBeVisible();
  // Both what went to stdout and to stderr, without the color codes.
  await expect(dialog.locator("[data-hook-output]")).toHaveText("✖ lint: 2 problems\na.txt:1 trailing space");
  expect(repo.log()).toEqual(["first"]);

  // Closing keeps the message to fix and try again.
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(page.locator("[data-commit-message]")).toHaveValue("feat: change");

  await page.getByRole("button", { name: "Commit", exact: true }).click();
  await dialog.locator("[data-hook-skip]").click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText("Commit created")).toBeVisible();
  expect(repo.log()).toEqual(["feat: change", "first"]);
  await expect(page.locator("[data-commit-message]")).toHaveValue("");
});

test("a commit-msg hook that refuses an amend can be skipped too", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "1\n", "first");
  repo.commit("a.txt", "2\n", "second");
  hook(repo, "commit-msg", "echo 'subject must start with a type'\nexit 1");
  await openRepo(repo);

  await page.getByLabel("Amend last commit").check();
  await page.locator("[data-commit-message]").fill("better subject");
  await page.getByRole("button", { name: "Amend", exact: true }).click();
  const dialog = page.locator("[data-hook-failure]");
  await expect(dialog.getByText("A Git hook stopped the amend")).toBeVisible();
  await expect(dialog.locator("[data-hook-output]")).toHaveText("subject must start with a type");
  await dialog.getByRole("button", { name: "Amend without hooks" }).click();
  await expect(page.getByText("Commit amended")).toBeVisible();
  expect(repo.log()).toEqual(["better subject", "first"]);
});
