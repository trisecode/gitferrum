import { createServer, type Server } from "node:http";
import { chmodSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test, expect, commitRow } from "./helpers";
import { AI_PORT } from "../playwright.config";

/**
 * Claude features against a local stand-in for the Anthropic Messages API
 * (the e2e bridge sends requests to AI_PORT with the key "test-key").
 */

type Seen = {
  url: string | undefined;
  key: string | undefined;
  auth: string | undefined;
  version: string | undefined;
  body: Record<string, any>;
};
let server: Server;
let seen: Seen[] = [];
/** How long the stand-in waits before answering (to see the "working" state). */
let delayMs = 0;

const COMMIT_REPLY = ["feat: add ", "a second line\n\nThe file now ", "ends with two."];
const EXPLAIN_REPLY = ["## Summary\n\nThe commit **adds** ", "a line.\n\n- one\n", "- `two`\n"];

const REVIEW_REPLY = [
  '<finding severity="low" file="a.txt" line="2">A debug line was left in.</finding>\n',
  '<finding severity="high" file="secret.txt" line="1">An API key is about to be committed.</finding>\n',
];

const PR_REPLY = ["Add a greeting ", "for new users\n\n## Summary\n\nGreets ", "people by name.\n"];

const CONFLICT_REPLY = [
  '<block index="1">\n<resolution>\nline 2 from main and feature\n</resolution>\n',
  "<reason>Both sides reworded line 2; this keeps both.</reason>\n</block>\n",
];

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
    req.on("end", () => setTimeout(() => {
      const body = raw ? JSON.parse(raw) : {};
      seen.push({
        url: req.url,
        key: req.headers["x-api-key"] as string | undefined,
        auth: req.headers["authorization"],
        version: req.headers["anthropic-version"] as string | undefined,
        body,
      });
      // An OpenAI-compatible server under /compat/v1.
      if (req.url === "/compat/v1/models") {
        res
          .writeHead(200, { "content-type": "application/json" })
          .end(JSON.stringify({ data: [{ id: "zeta-model" }, { id: "local-model" }] }));
        return;
      }
      if (req.method === "POST" && req.url === "/compat/v1/chat/completions") {
        const chunk = (content: string, finish: string | null) =>
          `data: ${JSON.stringify({ choices: [{ index: 0, delta: { content }, finish_reason: finish }] })}\n\n`;
        res
          .writeHead(200, { "content-type": "text/event-stream" })
          .end(chunk("docs: from ", null) + chunk("compat", "stop") + "data: [DONE]\n\n");
        return;
      }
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
      if (String(body.system).includes("squashed into one")) {
        res.writeHead(200, { "content-type": "text/event-stream" }).end(sse(["feat: add b ", "and c together"]));
        return;
      }
      if (String(body.system).includes("You review a change")) {
        const clean = JSON.stringify(body.messages).includes("all good");
        res.writeHead(200, { "content-type": "text/event-stream" }).end(sse(clean ? ["<no_findings/>"] : REVIEW_REPLY));
        return;
      }
      if (String(body.system).includes("pull request titles")) {
        res.writeHead(200, { "content-type": "text/event-stream" }).end(sse(PR_REPLY));
        return;
      }
      if (String(body.system).includes("merge conflicts")) {
        res.writeHead(200, { "content-type": "text/event-stream" }).end(sse(CONFLICT_REPLY));
        return;
      }
      const commit = String(body.system).includes("commit messages");
      res.writeHead(200, { "content-type": "text/event-stream" }).end(sse(commit ? COMMIT_REPLY : EXPLAIN_REPLY));
    }, delayMs));
  });
  await new Promise<void>((resolve) => server.listen(AI_PORT, "127.0.0.1", resolve));
});

test.afterAll(async () => {
  await new Promise((resolve) => server.close(resolve));
});

test.beforeEach(() => {
  seen = [];
  delayMs = 0;
});

test("writes a commit message for the staged changes", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "feat: first");
  repo.write("a.txt", "one\ntwo\n");
  await openRepo(repo);

  const generate = page.locator("[data-ai-generate]");
  // Amending: not offered.
  await page.getByLabel("Amend last commit").check();
  await expect(generate).toBeDisabled();
  await page.getByLabel("Amend last commit").uncheck();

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

test("writes a message for changes that are not staged yet, without staging them", async ({
  page,
  makeRepo,
  openRepo,
}) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "feat: first");
  await openRepo(repo);
  const generate = page.locator("[data-ai-generate]");
  // No changes: nothing to describe.
  await expect(generate).toBeDisabled();

  repo.write("a.txt", "one\ntwo\n");
  repo.write("b.txt", "brand new\n");
  await expect(generate).toBeEnabled();
  await generate.click();
  await expect(page.locator("[data-commit-message]")).toHaveValue(
    "feat: add a second line\n\nThe file now ends with two.",
  );
  expect(seen).toHaveLength(1);
  const prompt: string = seen[0].body.messages[0].content;
  expect(prompt).toContain("+two");
  expect(prompt).toContain("+brand new");
  // Nothing was staged.
  expect(repo.git("diff", "--cached", "--name-only").trim()).toBe("");
});

test("writes the message in the language chosen in Settings", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "feat: first");
  repo.write("a.txt", "one\ntwo\n");
  await openRepo(repo);

  const generate = page.locator("[data-ai-generate]");
  // By default the language follows the history.
  await generate.click();
  await expect(page.locator("[data-commit-message]")).toHaveValue(/feat: add/);
  expect(String(seen[0].body.system)).toContain("language, capitalization");

  await page.keyboard.press("ControlOrMeta+,");
  const dialog = page.getByRole("dialog", { name: "Settings" });
  await dialog.getByRole("button", { name: "AI" }).click();
  await dialog.getByLabel("Commit message language").selectOption("es");
  await dialog.getByRole("button", { name: "Close" }).click();

  await page.locator("[data-commit-message]").fill("");
  await generate.click();
  await expect(page.locator("[data-commit-message]")).toHaveValue(/feat: add/);
  expect(seen).toHaveLength(2);
  expect(String(seen[1].body.system)).toContain("write the message in Spanish");
});

test("asks before sending a large diff", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "feat: first");
  repo.write("big.txt", "a fairly long generated line of text\n".repeat(5000));
  await openRepo(repo);

  const generate = page.locator("[data-ai-generate]");
  await generate.click();
  const confirm = page.getByText("Send a large diff?");
  await expect(confirm).toBeVisible();
  await expect(page.getByText(/about [\d,.]+ tokens/)).toBeVisible();
  // Declining sends nothing and leaves the box as it was.
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(confirm).toBeHidden();
  await expect(generate).toBeEnabled();
  expect(seen).toHaveLength(0);
  await expect(page.locator("[data-commit-message]")).toHaveValue("");

  await generate.click();
  await page.getByRole("button", { name: "Send anyway" }).click();
  await expect(page.locator("[data-commit-message]")).toHaveValue(/feat: add/);
  expect(seen).toHaveLength(1);
  expect(seen[0].body.messages[0].content).toContain("+a fairly long generated line");
});

test("proposes a conflict resolution that the user reviews before saving", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "line 1\nline 2\nline 3\n", "base");
  repo.git("switch", "-q", "-c", "feature");
  repo.commit("a.txt", "line 1\nline 2 from feature\nline 3\n", "feature change");
  repo.git("switch", "-q", "main");
  repo.commit("a.txt", "line 1\nline 2 from main\nline 3\n", "main change");
  await openRepo(repo);

  await page.getByRole("button", { name: "Merge", exact: true }).click();
  await page.getByLabel("Merge from").selectOption("feature");
  await page.getByRole("button", { name: "Merge", exact: true }).last().click();
  await page.getByRole("button", { name: "Resolve Manually" }).click();
  await expect(page.getByText("1 block left to resolve")).toBeVisible();

  await page.locator("[data-ai-resolve-block]").click();
  const proposal = page.locator("[data-ai-proposal]");
  await expect(proposal).toContainText("line 2 from main and feature");
  await expect(proposal.locator("[data-ai-reason]")).toHaveText("Both sides reworded line 2; this keeps both.");
  // Proposed, not written: the block now uses it and the result shows it.
  await expect(page.locator('[data-conflict-choice="ai"]')).toHaveClass(/bg-accent/);
  await expect(page.getByText("1 block left to resolve")).toHaveCount(0);
  expect(repo.read("a.txt")).toContain("<<<<<<<");

  expect(seen).toHaveLength(1);
  const req = seen[0];
  expect(String(req.body.system)).toContain("merge conflicts");
  const prompt: string = req.body.messages[0].content;
  expect(prompt).toContain("<current>\nline 2 from main\n</current>");
  expect(prompt).toContain("<base>\nline 2\n</base>");
  expect(prompt).toContain("<incoming>\nline 2 from feature\n</incoming>");
  expect(prompt).toContain("commit: feature change");

  // Another choice still wins over the proposal, and back.
  await page.locator('[data-conflict-choice="ours"]').click();
  await page.locator('[data-conflict-choice="ai"]').click();
  await page.getByRole("button", { name: "Save and mark resolved" }).click();
  await expect(page.getByText("All conflicts resolved", { exact: true })).toBeVisible();
  expect(repo.read("a.txt")).toBe("line 1\nline 2 from main and feature\nline 3\n");
});

test("reviews the changes before committing, without staging them", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "first");
  await openRepo(repo);
  const reviewButton = page.locator("[data-ai-review]");
  await expect(reviewButton).toBeDisabled();

  repo.write("a.txt", "one\nconsole.log(x)\n");
  repo.write("secret.txt", "KEY=sk-live-123\n");
  await expect(reviewButton).toBeEnabled();
  await reviewButton.click();

  const result = page.locator("[data-ai-review-result]");
  await expect(result).toContainText("Review: 2 findings");
  // Most important first, whatever order the model used.
  const findings = result.locator("[data-ai-finding]");
  await expect(findings.nth(0)).toHaveAttribute("data-ai-finding", "high");
  await expect(findings.nth(0)).toContainText("secret.txt:1");
  await expect(findings.nth(0)).toContainText("An API key is about to be committed.");
  await expect(findings.nth(1)).toContainText("a.txt:2");

  const prompt: string = seen[0].body.messages[0].content;
  expect(prompt).toContain("+console.log(x)");
  expect(prompt).toContain("+KEY=sk-live-123");
  expect(repo.git("diff", "--cached", "--name-only").trim()).toBe("");

  // A finding opens its file's diff; back in Changes, the review is still there.
  await page.locator("[data-commit-message]").fill("wip: draft");
  await findings.nth(1).click();
  await expect(page.getByText("console.log(x)").first()).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(findings).toHaveCount(2);
  // So is the message being written.
  await expect(page.locator("[data-commit-message]")).toHaveValue("wip: draft");

  // Once the changed files are different, the review says so.
  repo.write("c.txt", "all good\n");
  await expect(result).toContainText("the changed files are different now");

  await reviewButton.click();
  await expect(result.locator("[data-ai-review-clean]")).toContainText("Nothing worth fixing found.");
  expect(seen).toHaveLength(2);
});

test("writes one message for commits squashed in an interactive rebase", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a\n", "c1");
  repo.commit("b.txt", "b\n", "add b");
  repo.commit("c.txt", "c\n", "wip c");
  repo.commit("d.txt", "d\n", "add d");
  await openRepo(repo);

  await commitRow(page, "c1").click({ button: "right" });
  await page.getByRole("button", { name: "Interactive rebase from here…" }).click();
  const dialog = page.getByRole("dialog", { name: "Interactive rebase" });
  const rows = dialog.locator("[draggable=true]");
  await expect(rows).toHaveCount(3);
  // No squash yet: no combined message.
  await expect(dialog.locator("[data-squash-group]")).toHaveCount(0);
  await rows.filter({ has: page.getByText("wip c", { exact: true }) }).locator("select").selectOption("squash");
  const group = dialog.locator("[data-squash-group]");
  await expect(group).toHaveCount(1);
  await expect(group).toContainText("with 1 more folded in");

  await group.locator("[data-ai-squash]").click();
  await expect(group.locator("[data-squash-message]")).toHaveValue("feat: add b and c together");
  const prompt: string = seen[0].body.messages[0].content;
  // The commits in rebase order, the one receiving the others first.
  expect(prompt.indexOf("<message>\nadd b")).toBeGreaterThan(-1);
  expect(prompt.indexOf("<message>\nadd b")).toBeLessThan(prompt.indexOf("<message>\nwip c"));
  expect(prompt).toContain("+c");
  expect(prompt).not.toContain("<message>\nadd d");

  await dialog.getByRole("button", { name: "Start rebase" }).click();
  await expect(page.getByText("Rebase completed")).toBeVisible();
  expect(repo.log()).toEqual(["add d", "feat: add b and c together", "c1"]);
  expect(repo.git("log", "-1", "--format=%B", "HEAD~1").trim()).toBe("feat: add b and c together");
});

test("writes a pull request title and description from the branch", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "base work");
  repo.git("remote", "add", "origin", "https://github.com/acme/app.git");
  repo.git("update-ref", "refs/remotes/origin/main", "HEAD");
  repo.git("switch", "-q", "-c", "greeting");
  repo.commit("pull_request_template.md", "## Summary\n", "chore: add template");
  repo.commit("hello.txt", "hello name\n", "feat: greet by name");
  await openRepo(repo);
  // The dialog used to loop on its own effects (effect_update_depth_exceeded).
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));

  await page.keyboard.press("ControlOrMeta+k");
  await page.keyboard.type("Create pull request");
  await page.keyboard.press("Enter");
  // The service is not reachable here: the base comes from the known branches.
  await expect(page.locator("#pr-base")).toHaveValue("main");
  await expect(page.getByRole("button", { name: "Create pull request" }).last()).toBeEnabled();
  await page.locator("#pr-body").fill("mention onboarding");
  await page.locator("[data-ai-pr-generate]").click();
  await expect(page.locator("#pr-title")).toHaveValue("Add a greeting for new users");
  await expect(page.locator("#pr-body")).toHaveValue("## Summary\n\nGreets people by name.");

  expect(seen).toHaveLength(1);
  const prompt: string = seen[0].body.messages[0].content;
  expect(prompt).toContain("<base>origin/main</base>");
  expect(prompt).toContain("- feat: greet by name");
  expect(prompt).not.toContain("base work");
  expect(prompt).toContain("+hello name");
  expect(prompt).toContain("<template>\n## Summary");
  expect(prompt).toContain("<developer_note>mention onboarding</developer_note>");
  expect(errors).toEqual([]);
});

test("shows that the assistant is working while it waits for an answer", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "line 1\nline 2\nline 3\n", "base");
  repo.git("switch", "-q", "-c", "feature");
  repo.commit("a.txt", "line 1\nline 2 from feature\nline 3\n", "feature change");
  repo.git("switch", "-q", "main");
  repo.commit("a.txt", "line 1\nline 2 from main\nline 3\n", "main change");
  repo.write("b.txt", "new\n");
  await openRepo(repo);
  delayMs = 1500;

  // The commit message: a sparkle with what it is doing, the box lit up.
  await page.locator("[data-ai-generate]").click();
  const working = page.locator("[data-ai-working]");
  await expect(working).toContainText("Writing…");
  await expect(page.locator("[data-commit-message]")).toHaveClass(/ai-working/);
  await expect(working).toHaveCount(0);
  await expect(page.locator("[data-commit-message]")).not.toHaveClass(/ai-working/);

  // Stop works from the indicator.
  await page.locator("[data-commit-message]").fill("");
  await page.locator("[data-ai-generate]").click();
  await page.locator("[data-ai-stop]").click();
  await expect(working).toHaveCount(0);
  await expect(page.locator("[data-commit-message]")).toHaveValue("");

  // A conflict block being proposed.
  repo.git("stash", "-u");
  await page.getByRole("button", { name: "Merge", exact: true }).click();
  await page.getByLabel("Merge from").selectOption("feature");
  await page.getByRole("button", { name: "Merge", exact: true }).last().click();
  await page.getByRole("button", { name: "Resolve Manually" }).click();
  await page.locator("[data-ai-resolve-block]").click();
  await expect(page.locator("[data-ai-resolving]")).toContainText("Proposing…");
  await expect(page.locator(".ai-working").first()).toBeVisible();
  await expect(page.locator("[data-ai-proposal]")).toBeVisible();
  await expect(page.locator("[data-ai-resolving]")).toHaveCount(0);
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
  await dialog.locator("#ai-model-anthropic").selectOption("claude-haiku-5-5");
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

  await page.evaluate(() => localStorage.removeItem("gitferrum-ai"));
});

test("shows a rejected key and opens the AI settings", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "first");
  repo.write("a.txt", "reject-me\n");
  repo.git("add", "a.txt");
  await openRepo(repo);

  await page.locator("[data-commit-message]").fill("draft");
  await page.locator("[data-ai-generate]").click();
  await expect(page.getByText("The provider rejected the API key.")).toBeVisible();
  await expect(page.getByRole("dialog", { name: "Settings" }).locator("#ai-key-anthropic")).toBeVisible();
  // What was typed is kept.
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-commit-message]")).toHaveValue("draft");
});

test("uses a custom OpenAI-compatible provider", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "first");
  repo.write("a.txt", "one\ntwo\n");
  repo.git("add", "a.txt");
  await openRepo(repo);

  await page.keyboard.press("ControlOrMeta+,");
  const dialog = page.getByRole("dialog", { name: "Settings" });
  await dialog.locator('[data-settings-tab="ai"]').click();
  await dialog.locator("[data-ai-add-provider]").click();
  await dialog.getByRole("button", { name: "Other compatible server…" }).click();

  const provider = dialog.locator('[data-ai-provider^="openai:"]');
  await expect(provider.getByRole("radio")).toBeChecked();
  const url = provider.getByLabel("Base URL");
  await url.fill(`http://127.0.0.1:${AI_PORT}/compat/v1/`);
  await url.blur();
  await provider.getByRole("button", { name: "Load" }).click();
  await expect(provider.locator("datalist option")).toHaveCount(2);
  await provider.getByLabel("Model").fill("local-model");
  await provider.getByLabel("Model").blur();
  await provider.locator("[data-ai-test]").click();
  await expect(provider.locator("[data-ai-test-result]")).toContainText("Works");
  await dialog.getByRole("button", { name: "Close" }).click();

  const generate = page.locator("[data-ai-generate]");
  await expect(generate).toHaveAttribute("aria-label", "Write message with Custom provider");
  seen = [];
  await generate.click();
  await expect(page.locator("[data-commit-message]")).toHaveValue("docs: from compat");
  expect(seen).toHaveLength(1);
  expect(seen[0].url).toBe("/compat/v1/chat/completions");
  // No key stored: nothing is sent.
  expect(seen[0].auth).toBeUndefined();
  expect(seen[0].body.model).toBe("local-model");
  expect(seen[0].body.messages[1].content).toContain("+two");
});

test("uses a subscription through its CLI", async ({ page, makeRepo, openRepo }) => {
  test.skip(process.platform === "win32", "shell script stand-in");
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "gitferrum-cli-")));
  const bin = join(dir, "claude");
  const log = join(dir, "args.txt");
  writeFileSync(
    bin,
    [
      "#!/bin/sh",
      'if [ "$1" = "--version" ]; then echo "9.9.9 (Claude Code)"; exit 0; fi',
      `echo "$@" > "${log}"`,
      `cat > "${log}.stdin"`,
      `echo '{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"chore: "}}}'`,
      `echo '{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"from cli"}}}'`,
      `echo '{"type":"result","is_error":false,"result":"chore: from cli"}'`,
      "",
    ].join("\n"),
  );
  chmodSync(bin, 0o755);
  try {
    const repo = makeRepo();
    repo.commit("a.txt", "one\n", "first");
    repo.write("a.txt", "one\ntwo\n");
    repo.git("add", "a.txt");
    await openRepo(repo);

    await page.keyboard.press("ControlOrMeta+,");
    const dialog = page.getByRole("dialog", { name: "Settings" });
    await dialog.locator('[data-settings-tab="ai"]').click();
    const claude = dialog.locator('[data-ai-provider="cli:claude"]');
    await claude.getByRole("radio").check();
    const path = claude.getByLabel("Program path");
    await path.fill(bin);
    await path.blur();
    await expect(claude.locator('[data-cli-status="found"]')).toContainText("9.9.9");
    await dialog.getByRole("button", { name: "Close" }).click();

    seen = [];
    await page.locator("[data-ai-generate]").click();
    await expect(page.locator("[data-commit-message]")).toHaveValue("chore: from cli");
    // Nothing went to an API.
    expect(seen).toHaveLength(0);
    expect(readFileSync(log, "utf8")).toContain("--no-session-persistence");
    expect(readFileSync(`${log}.stdin`, "utf8")).toContain("+two");
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
