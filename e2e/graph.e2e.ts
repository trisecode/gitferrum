import { test, expect, commitRow } from "./helpers";
import type { Page } from "@playwright/test";

/** A branch in the sidebar's branch list. */
const sidebarBranch = (page: Page, name: string) => page.locator(`[data-branch='${name}'] [draggable=true]`);

test.describe("drag and drop branches", () => {
  test("fast-forwards a branch by dropping the newer one on it", async ({ page, makeRepo, openRepo }) => {
    const repo = makeRepo();
    repo.commit("a.txt", "1\n", "base");
    repo.git("branch", "old");
    repo.commit("a.txt", "2\n", "newer");
    await openRepo(repo);

    await sidebarBranch(page, "main").dragTo(sidebarBranch(page, "old"));
    await page.getByRole("button", { name: "Fast-forward old to main" }).click();

    await expect(page.getByText("old moved to main")).toBeVisible();
    expect(repo.git("rev-parse", "old")).toBe(repo.git("rev-parse", "main"));
    expect(repo.head()).toBe("main");
  });

  test("merges by dropping a branch on the current one", async ({ page, makeRepo, openRepo }) => {
    const repo = makeRepo();
    repo.commit("a.txt", "1\n", "base");
    repo.git("switch", "-q", "-c", "feature");
    repo.commit("f.txt", "f\n", "feature work");
    repo.git("switch", "-q", "main");
    repo.commit("m.txt", "m\n", "main work");
    await openRepo(repo);

    await sidebarBranch(page, "feature").dragTo(sidebarBranch(page, "main"));
    await expect(page.getByRole("button", { name: "Rebase feature onto main" })).toBeVisible();
    await page.getByRole("button", { name: "Merge feature into main" }).click();

    await expect(commitRow(page, "Merge branch 'feature'")).toBeVisible();
    expect(repo.git("rev-list", "--parents", "-n1", "HEAD").split(" ")).toHaveLength(3);
  });

  test("rebases a branch by dropping it on a graph label", async ({ page, makeRepo, openRepo }) => {
    const repo = makeRepo();
    repo.commit("a.txt", "1\n", "base");
    repo.git("switch", "-q", "-c", "feature");
    repo.commit("f.txt", "f\n", "feature work");
    repo.git("switch", "-q", "main");
    repo.commit("m.txt", "m\n", "main work");
    await openRepo(repo);

    // Drag the sidebar branch onto the "main" label in the graph.
    await sidebarBranch(page, "feature").dragTo(page.locator("[data-commit-row] [data-ref='main']"));
    await page.getByRole("button", { name: "Rebase feature onto main" }).click();

    await expect(page.getByText("Rebase completed")).toBeVisible();
    expect(repo.head()).toBe("feature");
    expect(repo.log()).toEqual(["feature work", "main work", "base"]);
  });
});

test.describe("multi-select", () => {
  test("cherry-picks several commits in order", async ({ page, makeRepo, openRepo }) => {
    const repo = makeRepo();
    repo.commit("a.txt", "1\n", "base");
    repo.git("switch", "-q", "-c", "source");
    repo.commit("b.txt", "b\n", "pick one");
    repo.commit("x.txt", "x\n", "skip me");
    repo.commit("c.txt", "c\n", "pick two");
    repo.git("switch", "-q", "main");
    await openRepo(repo);

    const mod = process.platform === "darwin" ? "Meta" : "Control";
    await commitRow(page, "pick two").click({ modifiers: [mod] });
    await commitRow(page, "pick one").click({ modifiers: [mod] });
    await expect(page.getByText("2 commits selected")).toBeVisible();

    await page.getByRole("toolbar", { name: "Selected commits" }).getByRole("button", { name: "Cherry-pick" }).click();
    await expect(page.getByText("Cherry-picked 2 commits")).toBeVisible();
    expect(repo.log()).toEqual(["pick two", "pick one", "base"]);
    await expect(page.getByText("2 commits selected")).toHaveCount(0);
  });

  test("squashes a shift-click range through the rebase dialog", async ({ page, makeRepo, openRepo }) => {
    const repo = makeRepo();
    repo.commit("a.txt", "1\n", "base");
    repo.commit("b.txt", "b\n", "step 1");
    repo.commit("c.txt", "c\n", "step 2");
    repo.commit("d.txt", "d\n", "step 3");
    await openRepo(repo);

    await commitRow(page, "step 3").click();
    await commitRow(page, "step 1").click({ modifiers: ["Shift"] });
    await expect(page.getByText("3 commits selected")).toBeVisible();

    await page.getByRole("button", { name: "Squash" }).click();
    const rows = page.getByRole("dialog", { name: "Interactive rebase" }).locator("[draggable=true]").filter({ has: page.locator("select") });
    await expect(rows).toHaveCount(3);
    await expect(rows.nth(0).locator("select")).toHaveValue("pick");
    await expect(rows.nth(1).locator("select")).toHaveValue("squash");
    await expect(rows.nth(2).locator("select")).toHaveValue("squash");
    await page.getByRole("button", { name: "Start rebase" }).click();

    await expect(page.getByText("Rebase completed")).toBeVisible();
    expect(repo.log()).toEqual(["step 1", "base"]);
    expect(repo.git("show", "--name-only", "--format=", "HEAD").split("\n").sort()).toEqual(["b.txt", "c.txt", "d.txt"]);
  });

  test("squash is offered only for consecutive commits", async ({ page, makeRepo, openRepo }) => {
    const repo = makeRepo();
    repo.commit("a.txt", "1\n", "base");
    repo.commit("b.txt", "b\n", "step 1");
    repo.commit("c.txt", "c\n", "step 2");
    repo.commit("d.txt", "d\n", "step 3");
    await openRepo(repo);

    const mod = process.platform === "darwin" ? "Meta" : "Control";
    await commitRow(page, "step 3").click({ modifiers: [mod] });
    await commitRow(page, "step 1").click({ modifiers: [mod] });
    await expect(page.getByRole("button", { name: "Squash" })).toBeDisabled();
    await page.keyboard.press("Escape");
    await expect(page.getByText("2 commits selected")).toHaveCount(0);
  });
});

test.describe("graph filters", () => {
  test("hides and solos branches, and remembers it", async ({ page, makeRepo, openRepo }) => {
    const repo = makeRepo();
    repo.commit("a.txt", "1\n", "base");
    repo.git("switch", "-q", "-c", "side");
    repo.commit("s.txt", "s\n", "side work");
    repo.git("switch", "-q", "-c", "other", "main");
    repo.commit("o.txt", "o\n", "other work");
    repo.git("switch", "-q", "main");
    await openRepo(repo);
    await expect(commitRow(page, "side work")).toBeVisible();

    const side = page.locator("[data-branch='side']");
    await side.hover();
    await side.getByRole("button", { name: "Hide in graph" }).click();
    await expect(commitRow(page, "side work")).toHaveCount(0);
    await expect(commitRow(page, "other work")).toBeVisible();

    // Survives a reload (saved per repository).
    await page.reload();
    await page.waitForFunction(() => !!window.__e2e);
    await expect(page.locator("[data-commit-row]").first()).toBeVisible();
    await expect(commitRow(page, "side work")).toHaveCount(0);

    const other = page.locator("[data-branch='other']");
    await other.hover();
    await other.getByRole("button", { name: "Show only this branch" }).click();
    await expect(commitRow(page, "other work")).toBeVisible();
    await expect(commitRow(page, "side work")).toHaveCount(0);
    await expect(page.locator("[data-commit-row]")).toHaveCount(2);

    await page.getByRole("button", { name: "Filter graph" }).click();
    await page.getByRole("button", { name: "Clear filters" }).click();
    await expect(page.locator("[data-commit-row]")).toHaveCount(3);
  });

  test("dims commits by other authors", async ({ page, makeRepo, openRepo }) => {
    const repo = makeRepo();
    repo.commit("a.txt", "1\n", "mine");
    repo.write("b.txt", "b\n");
    repo.git("add", ".");
    repo.git("-c", "user.name=Someone Else", "-c", "user.email=else@example.com", "commit", "-q", "-m", "theirs");
    await openRepo(repo);

    await page.getByRole("button", { name: "Filter graph" }).click();
    await page.getByLabel("Only my commits").check();
    await expect(commitRow(page, "theirs")).toHaveClass(/opacity-35/);
    await expect(commitRow(page, "mine")).not.toHaveClass(/opacity-35/);

    await page.getByLabel("Only my commits").uncheck();
    await page.getByLabel("Author").fill("someone");
    await expect(commitRow(page, "mine")).toHaveClass(/opacity-35/);
    await expect(commitRow(page, "theirs")).not.toHaveClass(/opacity-35/);
  });
});

test.describe("command palette", () => {
  test("runs actions, checks out branches and jumps to commits", async ({ page, makeRepo, openRepo }) => {
    const repo = makeRepo();
    repo.commit("a.txt", "1\n", "first commit");
    repo.commit("a.txt", "2\n", "second commit");
    repo.git("branch", "topic", "HEAD~1");
    await openRepo(repo);
    const mod = process.platform === "darwin" ? "Meta" : "Control";
    const palette = page.getByRole("dialog", { name: "Command palette" });

    await page.keyboard.press(`${mod}+k`);
    await expect(palette).toBeVisible();
    await page.keyboard.type("create br");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("dialog", { name: "Create branch" })).toBeVisible();
    await page.keyboard.press("Escape");

    await page.keyboard.press(`${mod}+k`);
    await page.keyboard.type("topic");
    await expect(palette.getByRole("option").first()).toHaveText(/Check out topic/);
    await page.keyboard.press("Enter");
    await expect(page.getByText("Checked out topic")).toBeVisible();
    expect(repo.head()).toBe("topic");

    // Recently used commands come first on an empty query.
    await page.keyboard.press(`${mod}+k`);
    await expect(palette.getByRole("option").first()).toHaveText(/Check out|Create branch/);
    const sha = repo.git("rev-parse", "main").slice(0, 8);
    await page.keyboard.type(sha);
    await page.getByRole("option", { name: `Go to commit ${sha}` }).click();
    await expect(page.locator("[data-commit-row][data-selected]")).toContainText("second commit");
  });
});
