import { test, expect } from "./helpers";

test("stashes everything with a message, shows it, pops it", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "base");
  repo.write("a.txt", "one\ntwo\n");
  repo.write("new.txt", "fresh\n");
  await openRepo(repo);

  await page.locator("[data-stash-open]").click();
  const dialog = page.getByRole("dialog", { name: "Stash changes" });
  await dialog.getByLabel("Message (optional)").fill("half done");
  await expect(dialog.getByText("Include untracked files (1)")).toBeVisible();
  await dialog.locator("[data-stash-save]").click();

  await expect(page.getByText("Changes stashed")).toBeVisible();
  await expect.poll(() => repo.status()).toBe("");
  const item = page.locator("[data-stash='0']");
  await expect(item).toContainText("half done");

  // What it holds: the tracked change and the untracked file.
  await item.getByRole("button", { name: "half done" }).click();
  const view = page.locator("[data-stash-view]");
  await expect(view).toContainText("on main");
  await expect(view).toContainText("includes untracked files");
  const detail = page.locator("aside");
  await expect(detail.getByText("a.txt").first()).toBeVisible();
  await expect(detail.getByText("new.txt").first()).toBeVisible();

  await view.locator("[data-stash-view-pop]").click();
  await expect(page.getByText("Stash applied and dropped")).toBeVisible();
  await expect(page.locator("[data-stash]")).toHaveCount(0);
  await expect(view).toHaveCount(0);
  expect(repo.read("new.txt")).toBe("fresh\n");
  expect(repo.read("a.txt")).toBe("one\ntwo\n");
});

test("stashes only the selected files, applies, then drops after asking", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a\n", "base");
  repo.commit("b.txt", "b\n", "more");
  repo.write("a.txt", "a2\n");
  repo.write("b.txt", "b2\n");
  await openRepo(repo);

  await page.getByRole("button", { name: "a.txt" }).locator("xpath=..").getByRole("checkbox").check();
  await page.locator("[data-stash-open]").click();
  const dialog = page.getByRole("dialog", { name: "Stash changes" });
  await expect(dialog.getByText("Only the 1 selected file")).toBeVisible();
  await dialog.locator("[data-stash-save]").click();

  await expect(page.locator("[data-stash='0']")).toBeVisible();
  await expect.poll(() => repo.status()).toBe("M b.txt");
  expect(repo.read("a.txt")).toBe("a\n");

  const item = page.locator("[data-stash='0']");
  await item.hover();
  await item.locator("[data-stash-apply]").click();
  await expect(page.getByText("Applied stash@{0}")).toBeVisible();
  await expect.poll(() => repo.read("a.txt")).toBe("a2\n");
  await expect(page.locator("[data-stash]")).toHaveCount(1);

  await item.hover();
  await item.locator("[data-stash-drop]").click();
  await page.getByRole("button", { name: "Drop" }).last().click();
  await expect(page.locator("[data-stash]")).toHaveCount(0);
  expect(repo.git("stash", "list").trim()).toBe("");
});

test("turns a stash into a branch", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a\n", "base");
  repo.write("a.txt", "idea\n");
  repo.git("stash", "push", "-m", "an idea");
  await openRepo(repo);

  await page.locator("[data-stash='0']").click({ button: "right" });
  await page.getByRole("button", { name: "Branch from stash…" }).click();
  await page.getByLabel("New branch name").fill("idea");
  await page.getByRole("button", { name: "Create branch" }).click();

  await expect(page.getByText("Created idea from the stash")).toBeVisible();
  expect(repo.git("branch", "--show-current").trim()).toBe("idea");
  expect(repo.read("a.txt")).toBe("idea\n");
  await expect(page.locator("[data-stash]")).toHaveCount(0);
});
