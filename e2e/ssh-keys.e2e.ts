import { createServer, type Server } from "node:http";
import { readFileSync, rmSync, statSync } from "node:fs";
import { join } from "node:path";
import { test, expect } from "./helpers";
import { FORGE_PORT, SSH_DIR } from "../playwright.config";

/** GitHub's "add a key" endpoint: the first key is taken, the same one again is refused. */
let server: Server;
const added: { title: string; key: string }[] = [];

test.beforeAll(async () => {
  server = createServer((req, res) => {
    let body = "";
    req.on("data", (c) => (body += c));
    req.on("end", () => {
      res.setHeader("content-type", "application/json");
      if (req.method === "POST" && req.url === "/user/keys") {
        const key = JSON.parse(body);
        if (added.some((k) => k.key === key.key)) {
          res.writeHead(422);
          res.end(JSON.stringify({ message: "Validation Failed", errors: [{ message: "key is already in use" }] }));
          return;
        }
        added.push(key);
        res.writeHead(201);
        res.end(JSON.stringify({ id: added.length }));
        return;
      }
      res.writeHead(404);
      res.end('{"message":"Not Found"}');
    });
  });
  await new Promise<void>((resolve) => server.listen(FORGE_PORT, "127.0.0.1", resolve));
});

test.afterAll(async () => {
  await new Promise((resolve) => server.close(resolve));
});

test("makes an SSH key and adds it to the GitHub account", async ({ page, makeRepo, openRepo }) => {
  rmSync(SSH_DIR, { recursive: true, force: true });
  const repo = makeRepo();
  repo.commit("a.txt", "a\n", "first");
  await openRepo(repo);

  await page.getByRole("button", { name: "Settings" }).click();
  const dialog = page.getByRole("dialog", { name: "Settings" });
  await dialog.locator('[data-settings-tab="ssh"]').click();
  await expect(dialog.locator("[data-ssh-empty]")).toBeVisible();

  await dialog.locator("[data-ssh-new]").click();
  await expect(dialog.locator("[data-ssh-name]")).toHaveValue("id_ed25519");
  await dialog.locator("[data-ssh-kind='rsa']").click();
  await expect(dialog.locator("[data-ssh-name]")).toHaveValue("id_rsa");
  await dialog.locator("[data-ssh-kind='ed25519']").click();
  await dialog.locator("[data-ssh-name]").fill("my key");
  await dialog.locator("[data-ssh-comment]").fill("e2e@example.com");
  await dialog.locator("[data-ssh-create]").click();
  await expect(dialog.locator("[data-ssh-error]")).toHaveText("Use letters, numbers, dots, dashes and underscores.");

  await dialog.locator("[data-ssh-name]").fill("id_e2e");
  await dialog.locator("[data-ssh-create]").click();
  await expect(page.getByText("Created id_e2e")).toBeVisible();
  const row = dialog.locator("[data-ssh-key='id_e2e']");
  await expect(row.locator("[data-ssh-type]")).toHaveText("ED25519 256");
  await expect(row.locator("[data-ssh-fingerprint]")).toHaveText(/^SHA256:/);
  await expect(row.locator("[data-ssh-comment-text]")).toHaveText("e2e@example.com");
  const publicKey = readFileSync(join(SSH_DIR, "id_e2e.pub"), "utf8").trim();
  expect(publicKey).toMatch(/^ssh-ed25519 \S+ e2e@example\.com$/);
  expect(statSync(join(SSH_DIR, "id_e2e")).mode & 0o777).toBe(0o600);

  // The new key opens ready to add to a service.
  const panel = row.locator("[data-ssh-connect-panel]");
  await expect(panel.locator("[data-ssh-host]")).toHaveValue("github.com");
  await expect(panel.locator("[data-ssh-title]")).toHaveValue("GitFerrum (e2e@example.com)");
  await panel.locator("[data-ssh-title]").fill("Work laptop");
  await panel.locator("[data-ssh-upload]").click();
  await expect(page.getByText("Key added to your github.com account")).toBeVisible();
  expect(added).toEqual([{ title: "Work laptop", key: publicKey }]);

  await panel.locator("[data-ssh-upload]").click();
  await expect(panel.locator("[data-ssh-connect-error]")).toHaveText("That key is already on an account (yours or someone else's).");

  // A name already taken is refused.
  await dialog.locator("[data-ssh-new]").click();
  await expect(dialog.locator("[data-ssh-name]")).toHaveValue("id_ed25519");
  await dialog.locator("[data-ssh-name]").fill("id_e2e");
  await dialog.locator("[data-ssh-create]").click();
  await expect(dialog.locator("[data-ssh-error]")).toHaveText("A key with that name already exists.");
  await expect(dialog.locator("[data-ssh-key]")).toHaveCount(1);
});
