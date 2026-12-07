import { createServer, type Server } from "node:http";
import { test, expect } from "./helpers";
import { FORGE_PORT } from "../playwright.config";

/** Two GitHub repositories, acme/app and acme/api, signed in as "ana". */
let server: Server;

function pr(number: number, title: string, author: string, reviewers: string[], updated: string) {
  return {
    number,
    title,
    html_url: `https://github.com/acme/app/pull/${number}`,
    draft: false,
    user: { login: author },
    head: { ref: `b${number}`, sha: null, repo: { full_name: "acme/app" } },
    base: { ref: "main" },
    requested_reviewers: reviewers.map((login) => ({ login })),
    updated_at: updated,
    body: "",
    state: "open",
  };
}

function github(path: string): unknown {
  if (path === "/user") return { login: "ana" };
  if (path.startsWith("/repos/acme/app/pulls?"))
    return [pr(5, "Add dark mode", "bo", ["ana"], "2026-01-02T00:00:00Z"), pr(6, "Faster startup", "ana", ["bo"], "2026-01-03T00:00:00Z")];
  if (path === "/repos/acme/app/pulls/5") return pr(5, "Add dark mode", "bo", ["ana"], "2026-01-02T00:00:00Z");
  if (/^\/repos\/acme\/app\/(pulls|issues)\/5\/(files|reviews|comments)/.test(path)) return [];
  if (path.startsWith("/repos/acme/api/pulls?")) return [pr(9, "New endpoint", "cy", [], "2026-01-01T00:00:00Z")];
  if (path.startsWith("/repos/acme/app/issues?"))
    return [{ number: 42, title: "Login fails on Safari", html_url: "", user: { login: "eva" }, labels: [{ name: "bug" }], assignees: [{ login: "ana" }], updated_at: "" }];
  if (path.startsWith("/repos/acme/api/issues?"))
    return [{ number: 7, title: "Docs typo", html_url: "", user: { login: "eva" }, labels: [], assignees: [], updated_at: "" }];
  if (/^\/repos\/acme\/\w+$/.test(path)) return { default_branch: "main" };
  if (/\/check-runs/.test(path)) return { check_runs: [] };
  if (/\/status$/.test(path)) return { statuses: [] };
  return null;
}

test.beforeAll(async () => {
  server = createServer((req, res) => {
    const body = github(req.url ?? "/");
    res.writeHead(body === null ? 404 : 200, { "content-type": "application/json" });
    res.end(body === null ? '{"message":"Not Found"}' : JSON.stringify(body));
  });
  await new Promise<void>((resolve) => server.listen(FORGE_PORT, "127.0.0.1", resolve));
});

test.afterAll(async () => {
  await new Promise((resolve) => server.close(resolve));
});

test("groups repositories into a workspace and lists their pull requests and issues", async ({ page, makeRepo, openRepo }) => {
  const app = makeRepo();
  app.commit("a.txt", "a\n", "first app commit");
  app.git("remote", "add", "origin", "https://github.com/acme/app.git");
  const api = makeRepo();
  api.commit("b.txt", "b\n", "first api commit");
  api.git("remote", "add", "origin", "git@github.com:acme/api.git");
  api.write("notes.txt", "todo\n");
  const appName = app.path.split("/").pop()!;
  const apiName = api.path.split("/").pop()!;
  await openRepo(app);

  await page.locator("[data-launchpad-open]").click();
  const pad = page.getByRole("dialog", { name: "Launchpad" });
  await expect(pad.locator("[data-lp-title]")).toHaveText("Open repositories");
  await expect(pad.locator("[data-lp-repo]")).toHaveCount(1);

  // A workspace starts with the open repositories; add the other one.
  await pad.locator("[data-lp-new]").click();
  await page.keyboard.type("Acme");
  await page.keyboard.press("Enter");
  await expect(pad.locator("[data-lp-title]")).toHaveText("Acme");
  await page.evaluate((p) => (window.__e2e.nextDialog = p), api.path);
  await pad.locator("[data-lp-add]").click();
  const apiRow = pad.locator(`[data-lp-repo='${apiName}']`);
  await expect(apiRow.locator("[data-lp-branch]")).toHaveText("main");
  await expect(apiRow.locator("[data-lp-changes]")).toHaveText("1 change");
  await expect(apiRow.locator("[data-lp-sync]")).toHaveText("not published");
  await expect(pad.locator(`[data-lp-repo='${appName}'] [data-lp-changes]`)).toHaveText("clean");

  // Pull requests of both, what waits on me first.
  await expect(pad.locator("[data-lp-review-count]")).toHaveText("1");
  await pad.locator("[data-lp-tab='prs']").click();
  await expect(pad.locator("[data-lp-group='review'] [data-lp-pr]")).toHaveText([/Add dark mode/]);
  await expect(pad.locator("[data-lp-group='mine'] [data-lp-pr]")).toHaveText([/Faster startup/]);
  await expect(pad.locator("[data-lp-group='others'] [data-lp-pr]")).toHaveText([new RegExp(`${apiName}.*New endpoint`)]);

  await pad.locator("[data-lp-tab='issues']").click();
  await expect(pad.locator("[data-lp-group='assigned'] [data-lp-issue]")).toHaveText([/Login fails on Safari/]);
  await expect(pad.locator("[data-lp-group='others'] [data-lp-issue]")).toHaveText([/Docs typo/]);

  // A pull request opens for review in its repository.
  await pad.locator("[data-lp-tab='prs']").click();
  await pad.locator("[data-lp-pr]", { hasText: "Add dark mode" }).locator("button").first().click();
  await expect(pad).toHaveCount(0);
  await expect(page.locator("[data-pr-view='5']")).toBeVisible();

  // The workspace is remembered; Open all opens the rest.
  await page.keyboard.press("ControlOrMeta+Shift+K");
  await expect(pad.locator("[data-lp-title]")).toHaveText("Acme");
  await pad.locator("[data-lp-open-all]").click();
  await expect(pad.locator("[data-lp-open-all]")).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(page.locator(`[title='${api.path}']`).first()).toBeVisible();

  // Deleting it leaves the repositories alone.
  await page.locator("[data-launchpad-open]").click();
  await pad.locator("[data-lp-delete]").click();
  await pad.locator("[data-lp-delete-sure]").click();
  await expect(pad.locator("[data-lp-title]")).toHaveText("Open repositories");
  await expect(pad.locator("[data-lp-repo]")).toHaveCount(2);
});
