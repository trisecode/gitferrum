import { unlinkSync } from "node:fs";
import { join } from "node:path";
import { test, expect, commitRow } from "./helpers";

// Opening a real file would start apps on the machine running the tests:
// these check the menus and what is refused, not the apps themselves.
test("offers to open a file or show it, and says when it is not on disk", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "1\n", "base");
  repo.commit("gone.txt", "g\n", "add gone");
  unlinkSync(join(repo.path, "gone.txt"));
  repo.write("new.txt", "n\n");
  await openRepo(repo);

  const reveal = process.platform === "darwin" ? "Show in Finder" : process.platform === "win32" ? "Show in Explorer" : "Show in folder";

  await page.locator("label", { hasText: "new.txt" }).click({ button: "right" });
  await expect(page.getByRole("button", { name: "Open in editor" })).toBeVisible();
  await expect(page.getByRole("button", { name: reveal })).toBeVisible();
  await page.keyboard.press("Escape");

  // A deleted file: nothing to open.
  await page.getByRole("button", { name: "gone.txt", exact: true }).click({ button: "right" });
  await page.getByRole("button", { name: "Open in editor" }).click();
  await expect(page.getByText("The file is not in the working copy")).toBeVisible();
  expect(await page.evaluate(() => window.__e2e.calls.filter((c) => c.cmd === "open_in_editor").length)).toBe(1);

  // From a commit's file list too.
  await commitRow(page, "add gone").click();
  await page.locator('aside span[title="gone.txt"]').click({ button: "right" });
  await page.getByRole("button", { name: reveal }).click();
  await expect(page.getByText("The file is not in the working copy").last()).toBeVisible();
});
