import { test, expect, commitRow } from "./helpers";

test("interactive rebase drops one commit and squashes another", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a\n", "c1");
  repo.commit("b.txt", "b\n", "c2");
  repo.commit("c.txt", "c\n", "c3");
  repo.commit("d.txt", "d\n", "c4");
  await openRepo(repo);

  await commitRow(page, "c1").click({ button: "right" });
  await page.getByRole("button", { name: "Interactive rebase from here…" }).click();

  // Rows are oldest first: c2, c3, c4.
  const rows = page.getByRole("dialog", { name: "Interactive rebase" }).locator("[draggable=true]");
  await expect(rows).toHaveCount(3);
  await rows.filter({ has: page.getByText("c3", { exact: true }) }).locator("select").selectOption("drop");
  await rows.filter({ has: page.getByText("c4", { exact: true }) }).locator("select").selectOption("squash");
  await page.getByRole("button", { name: "Start rebase" }).click();

  await expect(page.getByText("Rebase completed")).toBeVisible();
  await expect(commitRow(page, "c3")).toHaveCount(0);
  expect(repo.log()).toEqual(["c2", "c1"]);
  expect(repo.git("show", "--name-only", "--format=", "HEAD").split("\n").sort()).toEqual(["b.txt", "d.txt"]);
  expect(repo.git("log", "-1", "--format=%B")).toContain("c4");
});

test("rebase stops on a conflict and can be aborted from the banner", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "1\n", "c1");
  repo.commit("a.txt", "2\n", "c2");
  repo.commit("a.txt", "3\n", "c3");
  await openRepo(repo);
  const before = repo.git("rev-parse", "HEAD");

  // Swapping two commits that edit the same line conflicts.
  await commitRow(page, "c1").click({ button: "right" });
  await page.getByRole("button", { name: "Interactive rebase from here…" }).click();
  await page.getByRole("dialog", { name: "Interactive rebase" }).locator("[draggable=true]").filter({ has: page.getByText("c3", { exact: true }) }).getByTitle("Move up").click();
  await page.getByRole("button", { name: "Start rebase" }).click();

  await expect(page.getByText("Rebase in progress")).toBeVisible();
  await page.getByRole("button", { name: "Abort" }).first().click();
  // Abort asks for confirmation.
  await page.getByRole("button", { name: "Abort" }).last().click();

  await expect(page.getByText("Rebase in progress")).toHaveCount(0);
  expect(repo.git("rev-parse", "HEAD")).toBe(before);
  expect(repo.log()).toEqual(["c3", "c2", "c1"]);
});

test("moving a commit above one it builds on shows a warning", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("base.txt", "0\n", "c1");
  repo.commit("greet.py", "def bye(name):\n    print(nme)\n", "add bye");
  repo.commit("notes.txt", "n\n", "notes");
  repo.commit("greet.py", "def bye(name):\n    print(name)\n", "fix typo");
  await openRepo(repo);

  await commitRow(page, "c1").click({ button: "right" });
  await page.getByRole("button", { name: "Interactive rebase from here…" }).click();
  const dialog = page.getByRole("dialog", { name: "Interactive rebase" });
  const rows = dialog.locator("[draggable=true]");
  await expect(rows).toHaveCount(3);
  await expect(dialog.locator("[data-reorder-risk]")).toHaveCount(0);

  // "notes" moved up touches nothing shared: still quiet.
  await rows.nth(1).getByTitle("Move up").click();
  await expect(dialog.locator("[data-reorder-risk]")).toHaveCount(0);

  // The fix above "add bye": warned, naming the commit and the file.
  await rows.nth(2).getByTitle("Move up").click();
  await rows.nth(1).getByTitle("Move up").click();
  const warning = dialog.locator("[data-reorder-risk]");
  await expect(warning).toHaveCount(1);
  await expect(warning).toContainText("greet.py");
  await expect(warning).toContainText(repo.git("rev-parse", "--short", "HEAD~2").trim());

  // Dropping "add bye" removes the reason for it.
  await rows.filter({ hasText: "add bye" }).locator("select").selectOption("drop");
  await expect(warning).toHaveCount(0);
});

test("stops at a commit to edit it, and adds staged changes to it", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a\n", "c1");
  repo.commit("b.txt", "b\n", "c2");
  repo.commit("c.txt", "c\n", "c3");
  await openRepo(repo);

  await commitRow(page, "c1").click({ button: "right" });
  await page.getByRole("button", { name: "Interactive rebase from here…" }).click();
  const rows = page.getByRole("dialog", { name: "Interactive rebase" }).locator("[draggable=true]");
  await rows.filter({ has: page.getByText("c2", { exact: true }) }).locator("select").selectOption("edit");
  // Its base stays, so c2 keeps its id where the rebase stops.
  const c2 = repo.git("rev-parse", "--short=7", "HEAD~1");
  await page.getByRole("button", { name: "Start rebase" }).click();

  await expect(page.getByText(`Stopped at ${c2} to edit it`)).toBeVisible();
  await expect(page.locator("[data-rebase-editing]")).toContainText(`Editing ${c2} c2`);
  await expect(page.locator("[data-rebase-step]")).toHaveText("1/2");
  // Skipping would drop the commit being edited.
  await expect(page.getByRole("button", { name: "Skip" })).toHaveCount(0);

  // Unstaged changes: refused with what to do.
  repo.write("b.txt", "b edited\n");
  await expect(page.getByRole("button", { name: "b.txt", exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByText("Stage the changed files to add them to the commit being edited")).toBeVisible();

  // Staged: they go into c2, and the rebase finishes.
  repo.git("add", "b.txt");
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByText("Rebase in progress")).toHaveCount(0);
  expect(repo.log()).toEqual(["c3", "c2", "c1"]);
  expect(repo.git("show", "HEAD~1:b.txt")).toBe("b edited");
  expect(repo.status()).toBe("");
});
