import { test, expect } from "./helpers";
import type { Repo } from "./helpers";

/** Git Flow already set up, as the git-flow tool leaves it. */
function setUp(repo: Repo) {
  repo.commit("a.txt", "line 1\nline 2\nline 3\n", "base");
  repo.git("branch", "develop");
  for (const [k, v] of [
    ["branch.master", "main"],
    ["branch.develop", "develop"],
    ["prefix.feature", "feature/"],
    ["prefix.release", "release/"],
    ["prefix.hotfix", "hotfix/"],
    ["prefix.versiontag", "v"],
  ]) {
    repo.git("config", `gitflow.${k}`, v);
  }
}

test("sets up Git Flow and starts a feature", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a\n", "base");
  await openRepo(repo);

  await page.locator("[data-flow-setup]").click();
  const dialog = page.getByRole("dialog", { name: "Set up Git Flow" });
  await expect(dialog.locator("[data-flow-main]")).toHaveValue("main");
  await expect(dialog.locator("[data-flow-develop]")).toHaveValue("develop");
  await expect(dialog.locator("[data-flow-develop-create]")).toHaveText("develop will be created from main.");
  // The same prefix twice is refused.
  await dialog.locator("[data-flow-prefix='release']").fill("feature/");
  await dialog.locator("[data-flow-submit]").click();
  await expect(dialog.locator("[data-flow-error]")).toHaveText("Each prefix must be set and different from the others.");
  await dialog.locator("[data-flow-prefix='release']").fill("release/");
  await dialog.locator("[data-flow-version-tag]").fill("v");
  await dialog.locator("[data-flow-submit]").click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText("Git Flow set up")).toBeVisible();
  expect(repo.git("config", "gitflow.branch.develop")).toBe("develop");
  expect(repo.git("config", "gitflow.prefix.versiontag")).toBe("v");
  expect(repo.git("rev-parse", "develop")).toBe(repo.git("rev-parse", "main"));
  await expect(page.locator("[data-flow-setup]")).toHaveCount(0);

  await page.locator("[data-flow-start]").click({ force: true });
  const start = page.getByRole("dialog", { name: "Git Flow" });
  await expect(start.locator("[data-flow-kind='feature']")).toHaveAttribute("aria-checked", "true");
  await expect(start).toContainText("from develop");
  await start.locator("[data-flow-kind='hotfix']").click();
  await expect(start).toContainText("from main");
  await start.locator("[data-flow-kind='feature']").click();
  await page.keyboard.type("login");
  await page.keyboard.press("Enter");
  await expect(page.getByText("Started feature/login")).toBeVisible();
  expect(repo.head()).toBe("feature/login");
  await expect(page.locator("[data-flow-branch='feature/login']")).toContainText("login");
});

test("finishes a release: merged into main, tagged, merged into develop", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  setUp(repo);
  repo.git("switch", "-q", "-c", "release/1.0.0", "develop");
  repo.commit("version.txt", "1.0.0\n", "bump version");
  await openRepo(repo);

  await page.locator("[data-flow-finish='release/1.0.0']").click({ force: true });
  const dialog = page.getByRole("dialog", { name: "Finish release/1.0.0" });
  const steps = dialog.locator("[data-flow-steps] > li");
  await expect(steps).toHaveText([
    /Merge release\/1\.0\.0 into main/,
    "Tag v1.0.0",
    /Merge release\/1\.0\.0 into develop/,
    "Delete release/1.0.0",
    "End on develop",
  ]);
  await dialog.locator("[data-flow-tag-message]").fill("Release 1.0.0");
  await dialog.locator("[data-flow-submit]").click();

  await expect(page.getByText("Finished release/1.0.0 and tagged v1.0.0. Push when ready.")).toBeVisible();
  expect(repo.head()).toBe("develop");
  expect(repo.git("branch", "--list", "release/1.0.0")).toBe("");
  expect(repo.git("tag", "-l", "--format=%(contents:subject)", "v1.0.0")).toBe("Release 1.0.0");
  expect(repo.git("rev-parse", "v1.0.0^{commit}")).toBe(repo.git("rev-parse", "main"));
  expect(repo.log("main")[0]).toBe("Merge branch 'release/1.0.0' into main");
  expect(repo.log("develop")[0]).toBe("Merge branch 'release/1.0.0' into develop");
});

test("finishes a feature again after resolving its conflict", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  setUp(repo);
  repo.git("switch", "-q", "develop");
  repo.commit("a.txt", "line 1\nline 2 from develop\nline 3\n", "develop change");
  repo.git("switch", "-q", "-c", "feature/x", "main");
  repo.commit("a.txt", "line 1\nline 2 from feature\nline 3\n", "feature change");
  await openRepo(repo);

  // From the branch's own menu.
  await page.locator("[data-branch='feature/x'] button").first().click({ button: "right" });
  await page.getByRole("button", { name: "Finish feature/x" }).click();
  const dialog = page.getByRole("dialog", { name: "Finish feature/x" });
  await expect(dialog.locator("[data-flow-tag-message]")).toHaveCount(0);
  await dialog.locator("[data-flow-submit]").click();

  await expect(page.getByText("Conflicts merging feature/x into develop.")).toBeVisible();
  await expect(page.locator("[data-flow-paused]")).toContainText("Finishing feature/x stopped on conflicts");
  expect(repo.head()).toBe("develop");

  await page.getByText("a.txt", { exact: true }).first().click();
  await page.getByRole("button", { name: "Take all incoming" }).click();
  await expect(page.getByText("All conflicts resolved", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByText("Merge in progress")).toHaveCount(0);

  await page.locator("[data-flow-continue]").click();
  await page.getByRole("dialog", { name: "Finish feature/x" }).locator("[data-flow-submit]").click();
  await expect(page.getByText("Finished feature/x")).toBeVisible();
  await expect(page.locator("[data-flow-paused]")).toHaveCount(0);
  expect(repo.git("branch", "--list", "feature/x")).toBe("");
  expect(repo.read("a.txt")).toBe("line 1\nline 2 from feature\nline 3\n");
  expect(repo.status()).toBe("");
});
