import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test, expect, commitRow } from "./helpers";

test("saves two commits as a patch and applies it back as commits", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "1\n", "base");
  repo.commit("a.txt", "1\n2\n", "feat: two");
  repo.commit("b.txt", "bee\n", "feat: bee");
  await openRepo(repo);

  const dest = join(repo.path, ".git", "out.patch");
  const mod = process.platform === "darwin" ? "Meta" : "Control";
  await commitRow(page, "feat: bee").click({ modifiers: [mod] });
  await commitRow(page, "feat: two").click({ modifiers: [mod] });
  await page.evaluate((p) => (window.__e2e.nextDialog = p), dest);
  await commitRow(page, "feat: two").click({ button: "right" });
  await page.getByRole("button", { name: "Save as patch…" }).click();
  await expect(page.getByText("Saved out.patch")).toBeVisible();
  const text = readFileSync(dest, "utf8");
  // Oldest first, so it applies from top to bottom.
  expect(text.indexOf("Subject: [PATCH] feat: two")).toBeLessThan(text.indexOf("Subject: [PATCH] feat: bee"));

  repo.git("reset", "-q", "--hard", "HEAD~2");
  await page.reload();
  await page.waitForFunction(() => !!window.__e2e);
  await page.evaluate((p) => (window.__e2e.nextDialog = p), repo.path);
  await page.getByRole("button", { name: "Open Repository" }).click();

  await page.keyboard.press("ControlOrMeta+k");
  await page.getByPlaceholder("Type a command, branch or commit SHA…").fill("Apply patch");
  await page.keyboard.press("Enter");
  const dialog = page.getByRole("dialog", { name: "Apply patch…" });
  await page.evaluate((p) => (window.__e2e.nextDialog = p), dest);
  await dialog.locator("[data-patch-choose]").click();

  await expect(dialog.locator("[data-patch-applies]")).toBeVisible();
  await expect(dialog.locator("[data-patch-commit]")).toHaveText(["feat: two", "feat: bee"]);
  await expect(dialog.locator("[data-patch-path='a.txt']")).toContainText("+1");
  await dialog.locator("[data-patch-apply-commits]").click();

  await expect(page.getByText("Patch applied as 2 commits")).toBeVisible();
  expect(repo.log()).toEqual(["feat: bee", "feat: two", "base"]);
  await expect(commitRow(page, "feat: bee")).toBeVisible();
});

test("applies a pasted diff to the working copy, and says when it does not apply", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\ntwo\n", "base");
  repo.write("a.txt", "one\nTWO\n");
  const diff = repo.git("diff");
  repo.git("checkout", "-q", "--", "a.txt");
  await openRepo(repo);

  await page.keyboard.press("ControlOrMeta+k");
  await page.getByPlaceholder("Type a command, branch or commit SHA…").fill("Apply patch");
  await page.keyboard.press("Enter");
  const dialog = page.getByRole("dialog", { name: "Apply patch…" });

  await dialog.locator("[data-patch-text]").fill("not a patch");
  await expect(dialog.getByText(/Not a patch git can read/)).toBeVisible();

  await dialog.locator("[data-patch-text]").fill(diff);
  await expect(dialog.locator("[data-patch-applies]")).toBeVisible();
  // A plain diff has no commits: only the working copy.
  await expect(dialog.locator("[data-patch-apply-commits]")).toHaveCount(0);
  await dialog.locator("[data-patch-apply-wc]").click();

  await expect(page.getByText("Patch applied to the working copy")).toBeVisible();
  expect(repo.read("a.txt")).toBe("one\nTWO\n");
  expect(repo.log()).toEqual(["base"]);

  // Again: already applied, so it no longer applies cleanly.
  await page.keyboard.press("ControlOrMeta+k");
  await page.getByPlaceholder("Type a command, branch or commit SHA…").fill("Apply patch");
  await page.keyboard.press("Enter");
  await dialog.locator("[data-patch-text]").fill(diff);
  await expect(dialog.locator("[data-patch-conflicts]")).toBeVisible();
});
