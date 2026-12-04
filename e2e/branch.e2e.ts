import { test, expect, commitRow } from "./helpers";

test("creates a branch at an older commit and checks it out", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "1\n", "first commit");
  repo.commit("a.txt", "2\n", "second commit");
  await openRepo(repo);

  await commitRow(page, "first commit").click({ button: "right" });
  await page.getByRole("button", { name: "Create branch here..." }).click();
  const dialog = page.getByRole("dialog", { name: "Create branch" });
  await dialog.getByLabel("New branch name").fill("feature/old");
  await dialog.getByRole("button", { name: "Create" }).click();

  await expect(dialog).toHaveCount(0);
  await expect(page.getByText("Created branch feature/old")).toBeVisible();
  expect(repo.head()).toBe("feature/old");
  expect(repo.log()).toEqual(["first commit"]);
});

test("creates a branch at HEAD without checking it out", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "1\n", "first commit");
  await openRepo(repo);

  await page.getByRole("button", { name: "Branch", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Create branch" });
  await dialog.getByLabel("New branch name").fill("side");
  await dialog.getByLabel("Check out after creating").uncheck();
  await dialog.getByRole("button", { name: "Create" }).click();

  await expect(commitRow(page, "first commit")).toContainText("side");
  expect(repo.head()).toBe("main");
  expect(repo.git("branch", "--list", "side")).toContain("side");
});

test("rejects an invalid branch name", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "1\n", "first commit");
  await openRepo(repo);

  await page.getByRole("button", { name: "Branch", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Create branch" });
  await dialog.getByLabel("New branch name").fill("bad..name");
  await dialog.getByRole("button", { name: "Create" }).click();

  await expect(page.getByText(/Invalid branch name/)).toBeVisible();
  await expect(dialog).toBeVisible();
  expect(repo.git("branch", "--list", "bad..name")).toBe("");
});
