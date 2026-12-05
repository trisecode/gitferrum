import { createServer, type Server } from "node:http";
import { test, expect, commitRow } from "./helpers";
import { AI_PORT } from "../playwright.config";

/**
 * Claude features against a local stand-in for the Anthropic Messages API
 * (the e2e bridge sends requests to AI_PORT with the key "test-key").
 */

type Seen = { key: string | undefined; version: string | undefined; body: Record<string, any> };
let server: Server;
let seen: Seen[] = [];

const COMMIT_REPLY = ["feat: add ", "a second line\n\nThe file now ", "ends with two."];
const EXPLAIN_REPLY = ["## Summary\n\nThe commit **adds** ", "a line.\n\n- one\n", "- `two`\n"];

function sse(pieces: string[]): string {
  const ev = (o: object) => `event: ${(o as { type: string }).type}\ndata: ${JSON.stringify(o)}\n\n`;
  return [
    ev({ type: "message_start", message: { id: "msg_1", role: "assistant", content: [] } }),
    ev({ type: "content_block_start", index: 0, content_block: { type: "text", text: "" } }),
    ...pieces.map((text) => ev({ type: "content_block_delta", index: 0, delta: { type: "text_delta", text } })),
    ev({ type: "content_block_stop", index: 0 }),
    ev({ type: "message_delta", delta: { stop_reason: "end_turn" }, usage: { output_tokens: 10 } }),
    ev({ type: "message_stop" }),
  ].join("");
}

test.beforeAll(async () => {
  server = createServer((req, res) => {
    let raw = "";
    req.on("data", (c) => (raw += c));
    req.on("end", () => {
      const body = raw ? JSON.parse(raw) : {};
      seen.push({
        key: req.headers["x-api-key"] as string | undefined,
        version: req.headers["anthropic-version"] as string | undefined,
        body,
      });
      if (req.method !== "POST" || req.url !== "/v1/messages") {
        res.writeHead(404).end();
        return;
      }
      if (JSON.stringify(body.messages).includes("reject-me")) {
        res
          .writeHead(401, { "content-type": "application/json" })
          .end(JSON.stringify({ type: "error", error: { type: "authentication_error", message: "invalid x-api-key" } }));
        return;
      }
      const commit = String(body.system).includes("commit messages");
      res.writeHead(200, { "content-type": "text/event-stream" }).end(sse(commit ? COMMIT_REPLY : EXPLAIN_REPLY));
    });
  });
  await new Promise<void>((resolve) => server.listen(AI_PORT, "127.0.0.1", resolve));
});

test.afterAll(async () => {
  await new Promise((resolve) => server.close(resolve));
});

test.beforeEach(() => {
  seen = [];
});

test("writes a commit message for the staged changes", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "feat: first");
  repo.write("a.txt", "one\ntwo\n");
  await openRepo(repo);

  // Nothing staged: nothing to describe.
  const generate = page.locator("[data-ai-generate]");
  await expect(generate).toBeDisabled();

  repo.git("add", "a.txt");
  await expect(generate).toBeEnabled();
  // A note typed first guides the message.
  await page.locator("[data-commit-message]").fill("mention the file");
  await generate.click();
  await expect(page.locator("[data-commit-message]")).toHaveValue(
    "feat: add a second line\n\nThe file now ends with two.",
  );

  expect(seen).toHaveLength(1);
  const req = seen[0];
  expect(req.key).toBe("test-key");
  expect(req.version).toBe("2026-10-21");
  expect(req.body.model).toBe("claude-opus-5-5");
  expect(req.body.stream).toBe(true);
  const prompt: string = req.body.messages[0].content;
  expect(prompt).toContain("+two");
  expect(prompt).toContain("feat: first");
  expect(prompt).toContain("<developer_note>mention the file</developer_note>");

  // The message commits like a typed one.
  await page.getByRole("button", { name: "Commit", exact: true }).click();
  await expect(commitRow(page, "feat: add a second line")).toBeVisible();
});

test("explains a commit with the model chosen in Settings", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "first");
  repo.commit("a.txt", "one\ntwo\n", "second");
  await openRepo(repo);

  await page.keyboard.press("ControlOrMeta+,");
  const dialog = page.getByRole("dialog", { name: "Settings" });
  await dialog.getByRole("button", { name: "AI" }).click();
  await expect(dialog.locator("[data-ai-key-status]")).toContainText("Key saved");
  await dialog.getByLabel("Model").selectOption("claude-haiku-5-5");
  await dialog.getByRole("button", { name: "Close" }).click();

  await commitRow(page, "second").click();
  await page.locator("[data-ai-explain]").click();
  const panel = page.locator("[data-ai-explanation]");
  await expect(panel.locator("strong")).toHaveText("adds");
  await expect(panel.locator("li")).toHaveCount(2);
  await expect(panel.locator("code")).toHaveText("two");

  expect(seen).toHaveLength(1);
  expect(seen[0].body.model).toBe("claude-haiku-5-5");
  expect(seen[0].body.messages[0].content).toContain("+two");
  // Kept while moving between commits.
  await commitRow(page, "first").click();
  await expect(page.locator("[data-ai-explain]")).toBeVisible();
  await commitRow(page, "second").click();
  await expect(panel.locator("strong")).toHaveText("adds");
  expect(seen).toHaveLength(1);

  await page.evaluate(() => localStorage.removeItem("gitferrum-ai-model"));
});

test("shows a rejected key and opens the AI settings", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "first");
  repo.write("a.txt", "reject-me\n");
  repo.git("add", "a.txt");
  await openRepo(repo);

  await page.locator("[data-commit-message]").fill("draft");
  await page.locator("[data-ai-generate]").click();
  await expect(page.getByText("The Anthropic API rejected the key.")).toBeVisible();
  await expect(page.getByRole("dialog", { name: "Settings" }).getByLabel("Anthropic API key")).toBeVisible();
  // What was typed is kept.
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-commit-message]")).toHaveValue("draft");
});
