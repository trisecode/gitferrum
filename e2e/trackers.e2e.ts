import { createServer, type Server } from "node:http";
import { test, expect } from "./helpers";
import { FORGE_PORT } from "../playwright.config";

/** Jira (ana@acme.io / "good"), Linear ("lin_good") and Azure DevOps (organization acme). */
let server: Server;
let azureToken = "pat_good";

const basic = (user: string, pass: string) => "Basic " + Buffer.from(`${user}:${pass}`).toString("base64");

function answer(method: string, url: string, auth: string, body: string): [number, unknown] {
  const path = url.split("?")[0];
  if (path.startsWith("/rest/api/3/")) {
    if (auth !== basic("ana@acme.io", "good")) return [401, { errorMessages: ["Unauthorized"] }];
    if (path === "/rest/api/3/myself") return [200, { displayName: "Ana Jira" }];
    if (path === "/rest/api/3/search/jql")
      return [200, { issues: [{ key: "WEB-7", fields: { summary: "Login fails on Safari", status: { name: "In Progress" }, issuetype: { name: "Bug" }, project: { name: "Web" }, updated: "" } }] }];
  }
  if (method === "POST" && path === "/graphql") {
    if (auth !== "lin_good") return [200, { errors: [{ message: "Authentication required", extensions: { code: "AUTHENTICATION_ERROR" } }] }];
    if (body.includes("assignedIssues"))
      return [200, { data: { viewer: { assignedIssues: { nodes: [{ identifier: "ENG-4", title: "Faster sync", url: "https://linear.app/acme/issue/ENG-4", updatedAt: "", branchName: "ana/eng-4-faster-sync", state: { name: "Todo" }, team: { key: "ENG", name: "Engineering" } }] } } } }];
    return [200, { data: { viewer: { name: "Ana Linear" } } }];
  }
  if (path.startsWith("/acme/_apis/")) {
    if (auth !== basic("", azureToken)) return [401, {}];
    if (path === "/acme/_apis/connectionData") return [200, { authenticatedUser: { descriptor: "ClaimsIdentity;ana", providerDisplayName: "Ana Azure" } }];
    if (path === "/acme/_apis/wit/wiql") return [200, { workItems: [{ id: 12 }] }];
    if (path === "/acme/_apis/wit/workitems")
      return [200, { value: [{ id: 12, fields: { "System.Title": "Export to CSV", "System.State": "Active", "System.WorkItemType": "User Story", "System.TeamProject": "Big Web", "System.ChangedDate": "" } }] }];
  }
  return [404, { message: "Not Found" }];
}

test.beforeAll(async () => {
  server = createServer((req, res) => {
    let body = "";
    req.on("data", (c) => (body += c));
    req.on("end", () => {
      const [status, json] = answer(req.method ?? "GET", req.url ?? "/", req.headers.authorization ?? "", body);
      res.writeHead(status, { "content-type": "application/json" });
      res.end(JSON.stringify(json));
    });
  });
  await new Promise<void>((resolve) => server.listen(FORGE_PORT, "127.0.0.1", resolve));
});

test.afterAll(async () => {
  await new Promise((resolve) => server.close(resolve));
});

test("connects Jira and Linear and makes a branch from an assigned issue", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a\n", "first");
  await openRepo(repo);

  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("dialog", { name: "Settings" });
  await settings.locator('[data-settings-tab="integrations"]').click();
  await expect(settings.locator("[data-trk-none]")).toBeVisible();

  // Jira: a wrong token is refused, the right one connects.
  await settings.locator("[data-trk-site]").fill("https://acme.atlassian.net/jira/software");
  await settings.locator("[data-trk-username]").fill("ana@acme.io");
  await settings.locator("[data-trk-token]").fill("bad");
  await settings.locator("[data-trk-connect]").click();
  await expect(settings.locator("[data-trk-error]")).toHaveText("The service did not accept the token (or the email). Check them and try again.");
  await settings.locator("[data-trk-token]").fill("good");
  await settings.locator("[data-trk-connect]").click();
  await expect(page.getByText("Connected to Jira · acme.atlassian.net as Ana Jira")).toBeVisible();
  await expect(settings.locator("[data-trk-account='Jira · acme.atlassian.net']")).toContainText("Ana Jira");

  await settings.locator("[data-trk-kind='linear']").click();
  await expect(settings.locator("[data-trk-site]")).toHaveCount(0);
  await settings.locator("[data-trk-token]").fill("lin_good");
  await settings.locator("[data-trk-connect]").click();
  await expect(settings.locator("[data-trk-account='Linear']")).toContainText("Ana Linear");
  await page.keyboard.press("Escape");

  await page.keyboard.press("ControlOrMeta+Shift+K");
  const pad = page.getByRole("dialog", { name: "Launchpad" });
  await pad.locator("[data-lp-tab='issues']").click();
  const jira = pad.locator("[data-lp-group='tracker:Jira · acme.atlassian.net']");
  await expect(jira.locator("[data-lp-tracker-issue]")).toHaveText([/WEB-7.*Login fails on Safari.*Bug.*In Progress/]);
  await expect(pad.locator("[data-lp-group='tracker:Linear'] [data-lp-tracker-issue='ENG-4']")).toContainText("Faster sync");

  await jira.locator("[data-lp-tracker-issue='WEB-7'] [data-lp-branch-from]").click();
  await expect(pad).toHaveCount(0);
  const dialog = page.getByRole("dialog", { name: "Create branch" });
  await expect(dialog.locator("#branch-name")).toHaveValue("web-7-login-fails-on-safari");
  await dialog.getByRole("button", { name: "Create" }).click();
  await expect(dialog).toHaveCount(0);
  expect(repo.head()).toBe("web-7-login-fails-on-safari");

  // Linear suggests its own name.
  await page.keyboard.press("ControlOrMeta+Shift+K");
  await pad.locator("[data-lp-tab='issues']").click();
  await pad.locator("[data-lp-tracker-issue='ENG-4'] [data-lp-branch-from]").click();
  await expect(page.getByRole("dialog", { name: "Create branch" }).locator("#branch-name")).toHaveValue("ana/eng-4-faster-sync");
});

test("asks to reconnect when a saved token stops working, and disconnects", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a\n", "first");
  await openRepo(repo);

  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("dialog", { name: "Settings" });
  await settings.locator('[data-settings-tab="integrations"]').click();
  await settings.locator("[data-trk-kind='azure']").click();
  await settings.locator("[data-trk-site]").fill("dev.azure.com/acme");
  await settings.locator("[data-trk-token]").fill("pat_good");
  await settings.locator("[data-trk-connect]").click();
  await expect(settings.locator("[data-trk-account='Azure DevOps · acme']")).toContainText("Ana Azure");
  await page.keyboard.press("Escape");

  await page.keyboard.press("ControlOrMeta+Shift+K");
  const pad = page.getByRole("dialog", { name: "Launchpad" });
  await pad.locator("[data-lp-tab='issues']").click();
  await expect(pad.locator("[data-lp-tracker-issue='12']")).toContainText("#12");
  await expect(pad.locator("[data-lp-tracker-issue='12']")).toContainText("Export to CSV");

  azureToken = "pat_rotated";
  await pad.getByRole("button", { name: "Refresh" }).click();
  const notice = pad.locator("[data-lp-tracker-auth='Azure DevOps · acme']");
  await expect(notice).toContainText("did not accept the saved token");
  await notice.getByRole("button", { name: "Reconnect" }).click();
  await expect(pad).toHaveCount(0);
  await expect(settings.locator('[data-settings-tab="integrations"]')).toHaveAttribute("aria-current", "page");

  await settings.locator("[data-trk-account='Azure DevOps · acme'] [data-trk-disconnect]").click();
  await expect(page.getByText("Disconnected from Azure DevOps · acme")).toBeVisible();
  await expect(settings.locator("[data-trk-none]")).toBeVisible();
  azureToken = "pat_good";
});
