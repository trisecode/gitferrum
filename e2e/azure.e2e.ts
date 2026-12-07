import { createServer, type Server } from "node:http";
import { test, expect } from "./helpers";
import { FORGE_PORT } from "../playwright.config";

/** Azure DevOps organization acme, project "Big Web", repository app, signed in as Ana. */
let server: Server;
let headSha = "";
const sent: { method: string; path: string; body: unknown }[] = [];
const repoBase = "/Big%20Web/_apis/git/repositories/app";

function pr(id: number, title: string, author: string, reviewers: { displayName: string; vote: number }[]) {
  return {
    pullRequestId: id,
    title,
    status: "active",
    isDraft: false,
    createdBy: { displayName: author },
    sourceRefName: `refs/heads/feature/${id}`,
    targetRefName: "refs/heads/main",
    lastMergeSourceCommit: { commitId: headSha },
    creationDate: "2026-01-02T00:00:00Z",
    description: "Adds the export.",
    reviewers,
  };
}

function answer(method: string, path: string): [number, unknown] {
  if (path === "/_apis/connectionData") return [200, { authenticatedUser: { id: "u-ana", providerDisplayName: "Ana" } }];
  if (path === `${repoBase}/pullrequests` && method === "GET")
    return [200, { value: [pr(31, "Export CSV", "Bo", [{ displayName: "Ana", vote: 0 }]), pr(32, "Faster search", "Ana", [{ displayName: "Bo", vote: 0 }])] }];
  if (path === `${repoBase}/pullrequests/31`) return [200, pr(31, "Export CSV", "Bo", [{ displayName: "Ana", vote: 0 }, { displayName: "Cy", vote: 10 }])];
  if (path === `${repoBase}/pullrequests/31/threads` && method === "GET")
    return [200, { value: [{ threadContext: { filePath: "/src/export.ts", rightFileStart: { line: 8 } }, comments: [{ author: { displayName: "Cy" }, content: "Nice", publishedDate: "2026-01-02T00:00:00Z", commentType: "text" }] }] }];
  if (path === `${repoBase}/pullrequests/31/iterations`) return [200, { value: [{ id: 1 }, { id: 2 }] }];
  if (path === `${repoBase}/pullrequests/31/iterations/2/changes`) return [200, { changeEntries: [{ item: { path: "/src/export.ts" }, changeType: "add" }] }];
  if (/\/commits\/\w+\/statuses$/.test(path)) return [200, { value: [{ state: "succeeded", context: { genre: "ci", name: "build" } }] }];
  if (path === repoBase) return [200, { defaultBranch: "refs/heads/main" }];
  if (method !== "GET") return [200, {}];
  return [404, { message: "Not Found" }];
}

test.beforeAll(async () => {
  server = createServer((req, res) => {
    let body = "";
    req.on("data", (c) => (body += c));
    req.on("end", () => {
      const path = (req.url ?? "/").split("?")[0];
      if (req.method !== "GET") sent.push({ method: req.method ?? "", path, body: body ? JSON.parse(body) : null });
      const [status, json] = answer(req.method ?? "GET", path);
      res.writeHead(status, { "content-type": "application/json" });
      res.end(JSON.stringify(json));
    });
  });
  await new Promise<void>((resolve) => server.listen(FORGE_PORT, "127.0.0.1", resolve));
});

test.afterAll(async () => {
  await new Promise((resolve) => server.close(resolve));
});

test("lists Azure DevOps pull requests in the Launchpad and approves one", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a\n", "first");
  repo.git("remote", "add", "origin", "https://ana@dev.azure.com/acme/Big%20Web/_git/app");
  headSha = repo.git("rev-parse", "HEAD");
  await openRepo(repo);

  // Its pull requests show in the sidebar, with CI.
  await expect(page.locator("[data-pr='31']")).toContainText("Export CSV");
  await expect(page.locator("[data-pr='31'] [data-ci]")).toHaveAttribute("data-ci", "success");

  await page.locator("[data-launchpad-open]").click();
  const pad = page.getByRole("dialog", { name: "Launchpad" });
  await expect(pad.locator("[data-lp-review-count]")).toHaveText("1");
  await pad.locator("[data-lp-tab='prs']").click();
  await expect(pad.locator("[data-lp-group='review'] [data-lp-pr]")).toHaveText([/Export CSV/]);
  await expect(pad.locator("[data-lp-group='mine'] [data-lp-pr]")).toHaveText([/Faster search/]);

  await pad.locator("[data-lp-pr]", { hasText: "Export CSV" }).locator("button").first().click();
  const view = page.locator("[data-pr-view='31']");
  await expect(view).toContainText("feature/31 → main");
  await expect(view).toContainText("Adds the export.");
  await expect(view.locator("[data-pr-files]")).toContainText("src/export.ts");
  await expect(view.locator("[data-pr-reviews]")).toContainText("Cy");
  await expect(view.locator("[data-pr-comments]")).toContainText("src/export.ts:8");

  await view.getByRole("textbox").fill("Ship it");
  await view.getByRole("button", { name: "Approve" }).click();
  await expect(page.getByText("Review submitted")).toBeVisible();
  expect(sent).toEqual([
    { method: "PUT", path: `${repoBase}/pullrequests/31/reviewers/u-ana`, body: { vote: 10 } },
    { method: "POST", path: `${repoBase}/pullrequests/31/threads`, body: { comments: [{ content: "Ship it", commentType: 1 }], status: 1 } },
  ]);
});
