import { createServer, type Server } from "node:http";
import { test, expect, commitRow } from "./helpers";
import { FORGE_PORT } from "../playwright.config";

/**
 * Pull requests, CI and issues against a local stand-in for the GitHub and
 * GitLab APIs (the e2e bridge sends every API call to FORGE_PORT).
 */

type Posted = { path: string; body: Record<string, unknown> };
let server: Server;
let posted: Posted[] = [];
/** HEAD of the repository under test: the pull request's head commit. */
let headSha = "";

function github(path: string): unknown {
  const prBase = "/repos/acme/app";
  const pr = {
    number: 5,
    title: "Add dark mode",
    html_url: "https://github.com/acme/app/pull/5",
    draft: false,
    user: { login: "ana" },
    head: { ref: "dark-mode", sha: headSha, repo: { full_name: "acme/app" } },
    base: { ref: "main" },
    updated_at: "2026-01-01T00:00:00Z",
    body: "Adds a **dark** theme.",
    state: "open",
    merged_at: null,
  };
  if (path === prBase) return { default_branch: "main" };
  if (path.startsWith(`${prBase}/pulls?`)) return [pr];
  if (path === `${prBase}/pulls/5`) return pr;
  if (path.startsWith(`${prBase}/pulls/5/files`))
    return [{ filename: "src/theme.css", status: "added", additions: 40, deletions: 2 }];
  if (path.startsWith(`${prBase}/pulls/5/reviews`))
    return [{ user: { login: "luis" }, state: "CHANGES_REQUESTED", body: "Contrast is low", submitted_at: "2026-01-02T00:00:00Z" }];
  if (path.startsWith(`${prBase}/issues/5/comments`))
    return [{ user: { login: "luis" }, body: "Looks close", created_at: "2026-01-02T00:00:00Z" }];
  if (path.startsWith(`${prBase}/pulls/5/comments`))
    return [{ user: { login: "luis" }, body: "Use a variable", created_at: "2026-01-03T00:00:00Z", path: "src/theme.css", line: 12 }];
  if (path.startsWith(`${prBase}/issues?`))
    return [
      { number: 42, title: "Login fails on Safari", html_url: "https://github.com/acme/app/issues/42", user: { login: "eva" }, labels: [{ name: "bug" }], assignees: [], updated_at: "" },
      // The issues endpoint lists pull requests too: not an issue.
      { number: 5, title: "Add dark mode", pull_request: {}, user: { login: "ana" }, labels: [], assignees: [] },
    ];
  const runs = path.match(/\/commits\/([0-9a-f]+)\/check-runs/);
  if (runs)
    return {
      check_runs:
        runs[1] === headSha
          ? [
              { name: "build", status: "completed", conclusion: "success", html_url: "https://ci.example/1", output: { title: "Built" } },
              { name: "test", status: "completed", conclusion: "failure", html_url: "https://ci.example/2", output: { title: "2 failed" } },
            ]
          : [],
    };
  if (/\/commits\/[0-9a-f]+\/status$/.test(path)) return { statuses: [] };
  return null;
}

test.beforeAll(async () => {
  server = createServer((req, res) => {
    let raw = "";
    req.on("data", (c) => (raw += c));
    req.on("end", () => {
      const path = req.url ?? "/";
      if (req.method === "POST") {
        posted.push({ path, body: raw ? JSON.parse(raw) : {} });
        res.writeHead(201, { "content-type": "application/json" }).end("{}");
        return;
      }
      // GitLab: an empty project with no merge requests or issues.
      const body = path.startsWith("/projects/") ? (path.includes("?") || path.endsWith("/issues") ? [] : { default_branch: "main" }) : github(path);
      if (body === null) {
        res.writeHead(404, { "content-type": "application/json" }).end('{"message":"Not Found"}');
        return;
      }
      res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(body));
    });
  });
  await new Promise<void>((resolve) => server.listen(FORGE_PORT, "127.0.0.1", resolve));
});

test.afterAll(async () => {
  await new Promise((resolve) => server.close(resolve));
});

test.beforeEach(() => {
  posted = [];
});

test("lists pull requests with CI, reviews one and approves it", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a", "first");
  repo.commit("b.txt", "b", "second");
  repo.git("remote", "add", "origin", "https://github.com/acme/app.git");
  headSha = repo.git("rev-parse", "HEAD");
  await openRepo(repo);

  const row = page.locator("[data-pr='5']");
  await expect(row).toContainText("Add dark mode");
  // One check failed: the whole build is a failure, on the PR and its commit.
  await expect(row.locator("[data-ci]")).toHaveAttribute("data-ci", "failure");
  await expect(commitRow(page, "second").locator("[data-ci]")).toHaveAttribute("data-ci", "failure");

  await row.click();
  const view = page.locator("[data-pr-view='5']");
  await expect(view).toContainText("dark-mode → main");
  // The description is shown as text, never as HTML.
  await expect(view).toContainText("Adds a **dark** theme.");
  await expect(view.locator("[data-pr-checks]")).toContainText("1 of 2 passed");
  await expect(view.locator("[data-pr-files]")).toContainText("src/theme.css");
  await expect(view.locator("[data-pr-reviews]")).toContainText("luis");
  // Conversation and line comments, in date order, with their file and line.
  await expect(view.locator("[data-pr-comments]")).toContainText("src/theme.css:12");

  await view.getByRole("textbox").fill("Ship it");
  await view.getByRole("button", { name: "Approve" }).click();
  await expect(page.getByText("Review submitted")).toBeVisible();
  expect(posted).toEqual([{ path: "/repos/acme/app/pulls/5/reviews", body: { event: "APPROVE", body: "Ship it" } }]);

  // Picking a commit leaves the review.
  await commitRow(page, "first").click();
  await expect(view).toHaveCount(0);
});

test("creates a branch named after an issue", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a", "first");
  repo.git("remote", "add", "origin", "git@github.com:acme/app.git");
  headSha = repo.git("rev-parse", "HEAD");
  await openRepo(repo);

  const issue = page.locator("[data-issue='42']");
  await expect(issue).toContainText("Login fails on Safari");
  // Pull requests are not listed as issues.
  await expect(page.locator("[data-issue='5']")).toHaveCount(0);

  await issue.click({ button: "right" });
  await page.getByRole("button", { name: "Create branch for this issue" }).click();
  const dialog = page.getByRole("dialog", { name: "Create branch" });
  await expect(dialog.getByRole("textbox").first()).toHaveValue("42-login-fails-on-safari");
  await dialog.getByRole("textbox").first().press("Enter");
  await expect.poll(() => repo.head()).toBe("42-login-fails-on-safari");
});

test("calls them merge requests on GitLab", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a", "first");
  repo.git("remote", "add", "origin", "https://gitlab.com/acme/app.git");
  await openRepo(repo);
  await expect(page.getByText("Merge requests", { exact: true })).toBeVisible();
  await expect(page.getByText("Pull requests", { exact: true })).toHaveCount(0);
});
