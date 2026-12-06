import { test, expect } from "./helpers";
import type { Page } from "@playwright/test";

const sidebarBranch = (page: Page, name: string) => page.locator(`[data-branch='${name}'] [draggable=true]`);

test("tells which files a merge would conflict in, before merging", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "1\n2\n3\n", "base");
  repo.commit("b.txt", "b\n", "add b");
  repo.git("switch", "-q", "-c", "feature");
  repo.commit("a.txt", "1\nfeature\n3\n", "feature a");
  repo.commit("b.txt", "b feature\n", "feature b");
  repo.git("switch", "-q", "-c", "clean", "main");
  repo.commit("c.txt", "c\n", "clean work");
  repo.git("switch", "-q", "main");
  repo.commit("a.txt", "1\nmain\n3\n", "main a");
  repo.commit("b.txt", "b main\n", "main b");
  await openRepo(repo);
  const head = repo.git("rev-parse", "HEAD");

  // The merge dialog, for each branch picked.
  await page.getByRole("button", { name: "Merge", exact: true }).click();
  await page.getByLabel("Merge from").selectOption("feature");
  const forecast = page.locator("[data-merge-forecast]");
  await expect(forecast).toHaveAttribute("data-merge-forecast", "conflicts");
  await expect(forecast).toContainText("Would conflict in 2 files");
  await expect(forecast.locator("[data-forecast-file]")).toHaveText(["a.txt", "b.txt"]);
  await page.getByLabel("Merge from").selectOption("clean");
  await expect(forecast).toHaveAttribute("data-merge-forecast", "clean");
  await expect(forecast).toContainText("No conflicts expected");
  await page.getByRole("button", { name: "Cancel" }).click();

  // Dropping a branch on another says it too.
  await sidebarBranch(page, "feature").dragTo(sidebarBranch(page, "main"));
  await expect(page.locator("[data-merge-forecast]")).toContainText("Would conflict in 2 files");
  await expect(page.locator("[data-merge-forecast]")).toContainText("a.txt, b.txt");
  await page.keyboard.press("Escape");

  // Nothing was merged or touched.
  expect(repo.git("rev-parse", "HEAD")).toBe(head);
  expect(repo.status()).toBe("");
});
