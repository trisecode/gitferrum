import { test, expect, commitRow } from "./helpers";

test("compares a branch with the current one, both ways and directly", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("shared.txt", "one\n", "base");
  repo.git("switch", "-q", "-c", "feature");
  repo.commit("feature.txt", "f\n", "feat: add feature");
  repo.commit("shared.txt", "one\ntwo\n", "feat: extend shared");
  repo.git("switch", "-q", "main");
  repo.commit("main.txt", "m\n", "main only");
  await openRepo(repo);

  await page.locator("[data-branch='feature']").click({ button: "right" });
  await page.getByRole("button", { name: "Compare with main" }).click();

  const view = page.locator("[data-compare]");
  await expect(view.locator("[data-compare-from]")).toHaveText("main");
  await expect(view.locator("[data-compare-to]")).toHaveText("feature");
  const counts = view.locator("[data-compare-counts]");
  await expect(counts).toContainText("2 commits only in feature");
  await expect(counts).toContainText("1 commit only in main");
  await expect(view.locator("[data-compare-commit]")).toHaveCount(2);
  // Since they diverged: main's own file is not part of it.
  const detail = page.locator("aside");
  await expect(detail.getByText("feature.txt").first()).toBeVisible();
  await expect(detail.getByText("main.txt")).toHaveCount(0);

  // Directly: main.txt shows up, deleted on the way to feature.
  await view.locator("[data-compare-mode='direct']").click();
  await expect(detail.getByText("main.txt").first()).toBeVisible();
  await view.locator("[data-compare-mode='since']").click();
  await expect(detail.getByText("main.txt")).toHaveCount(0);

  // Swapped: what main has that feature does not.
  await view.locator("[data-compare-swap]").click();
  await expect(view.locator("[data-compare-from]")).toHaveText("feature");
  await expect(view.locator("[data-compare-commit]")).toHaveCount(1);
  await expect(detail.getByText("main.txt").first()).toBeVisible();

  // A commit from the list opens it; the comparison is one click away.
  await view.locator("[data-compare-commit]").first().click();
  await expect(page.locator("[data-compare-back]")).toBeVisible();
  await expect(view).toHaveCount(0);
  await page.locator("[data-compare-back]").click();
  await expect(page.locator("[data-compare]")).toBeVisible();
});

test("compares two selected commits", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "1\n", "first");
  repo.commit("a.txt", "1\n2\n", "second");
  repo.commit("b.txt", "b\n", "third");
  repo.commit("c.txt", "c\n", "fourth");
  await openRepo(repo);

  const mod = process.platform === "darwin" ? "Meta" : "Control";
  await commitRow(page, "third").click({ modifiers: [mod] });
  await commitRow(page, "first").click({ modifiers: [mod] });
  await page.getByRole("toolbar", { name: "Selected commits" }).locator("[data-compare-selected]").click();

  const view = page.locator("[data-compare]");
  const short = (rev: string) => repo.git("rev-parse", "--short", rev).trim();
  await expect(view.locator("[data-compare-from]")).toHaveText(short("HEAD~3"));
  await expect(view.locator("[data-compare-to]")).toHaveText(short("HEAD~1"));
  await expect(view.locator("[data-compare-mode='direct']")).toHaveAttribute("aria-pressed", "true");
  await expect(view.locator("[data-compare-commit]")).toHaveCount(2);
  const detail = page.locator("aside");
  await expect(detail.getByText("b.txt").first()).toBeVisible();
  await expect(detail.getByText("c.txt")).toHaveCount(0);
  // The selection is done with.
  await expect(page.getByText("2 commits selected")).toHaveCount(0);
});
