import { writeFileSync, existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { crc32, deflateSync } from "node:zlib";
import { test, expect, commitRow } from "./helpers";

/** A 1×1 PNG of one RGBA colour. */
function png(r: number, g: number, b: number): string {
  const chunk = (type: string, data: Buffer) => {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(body));
    return Buffer.concat([len, body, crc]);
  };
  const ihdr = Buffer.from([0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0]);
  const pixels = deflateSync(Buffer.from([0, r, g, b, 255]));
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", pixels),
    chunk("IEND", Buffer.alloc(0)),
  ]).toString("base64");
}

const RED_PNG = png(255, 0, 0);
const BLUE_PNG = png(0, 0, 255);

test("highlights changed words and can ignore whitespace", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.js", "function total() {\nreturn price * 2;\n}\n", "base");
  repo.write("a.js", "function total() {\n    return cost * 2;\n}\n");
  await openRepo(repo);

  await page.getByRole("button", { name: "a.js" }).click();
  const hunk = page.locator("[data-hunk]");
  await expect(hunk).toHaveCount(1);
  // Re-indented and renamed: the new indentation and word are marked.
  await expect(hunk.locator(".word-add").filter({ hasText: "cost" })).toHaveCount(1);
  await expect(hunk.locator(".word-remove").filter({ hasText: "price" })).toHaveCount(1);
  await expect(hunk.getByRole("button", { name: "Stage hunk" })).toBeVisible();

  // Word diff off: no marks.
  await page.locator("[data-diff-option='word-diff']").uncheck();
  await expect(hunk.locator(".word-add")).toHaveCount(0);
  await page.locator("[data-diff-option='word-diff']").check();

  // Ignoring whitespace: still the renamed word, no hunk staging.
  await page.locator("[data-diff-option='ignore-whitespace']").check();
  await expect(hunk.getByRole("button", { name: "Stage hunk" })).toHaveCount(0);
  await expect(hunk).toContainText("cost");

  // A change that is only re-indentation leaves nothing to show.
  // (The open diff follows the file: the watcher reloads it.)
  repo.write("a.js", "function total() {\n    return price * 2;\n}\n");
  await expect(page.locator("[data-whitespace-only]")).toBeVisible();
  await expect(page.locator("[data-hunk]")).toHaveCount(0);

  await page.locator("[data-diff-option='ignore-whitespace']").uncheck();
  await expect(page.locator("[data-hunk]")).toHaveCount(1);
});

test("shows an image change side by side and as a swipe", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  writeFileSync(join(repo.path, "logo.png"), Buffer.from(RED_PNG, "base64"));
  repo.git("add", "logo.png");
  repo.git("commit", "-q", "-m", "add logo");
  writeFileSync(join(repo.path, "logo.png"), Buffer.from(BLUE_PNG, "base64"));
  repo.git("commit", "-q", "-am", "blue logo");
  await openRepo(repo);

  await commitRow(page, "blue logo").click();
  const diff = page.locator("[data-image-diff]");
  await expect(diff.locator("[data-image-side='before'] img")).toHaveAttribute("src", `data:image/png;base64,${RED_PNG}`);
  await expect(diff.locator("[data-image-side='after'] img")).toHaveAttribute("src", `data:image/png;base64,${BLUE_PNG}`);
  await expect(diff).toContainText("1×1");

  await diff.getByRole("button", { name: "Swipe" }).click();
  await expect(diff.getByRole("slider")).toBeVisible();

  // The first commit added it: only an "after" side.
  await commitRow(page, "add logo").click();
  await expect(page.locator("[data-image-side='after']")).toBeVisible();
  await expect(page.locator("[data-image-side='before']")).toHaveCount(0);
});

test("opens the external diff tool and resolves with the merge tool", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  const out = join(repo.path, ".git", "difftool-out.txt");
  // Stand-in tools from git config: copy what they are given.
  repo.git("config", "diff.tool", "e2e");
  repo.git("config", "difftool.e2e.cmd", `cp "$REMOTE" "${out}"`);
  repo.git("config", "merge.tool", "e2e");
  repo.git("config", "mergetool.e2e.cmd", 'cp "$REMOTE" "$MERGED"');
  repo.git("config", "mergetool.e2e.trustExitCode", "true");

  repo.commit("a.txt", "line 1\nline 2\n", "base");
  repo.write("a.txt", "line 1\nline 2 edited\n");
  await openRepo(repo);

  await page.getByRole("button", { name: "a.txt" }).click();
  await page.getByRole("button", { name: "Open in external diff tool" }).click();
  await expect.poll(() => existsSync(out) && readFileSync(out, "utf8")).toBe("line 1\nline 2 edited\n");

  // A conflict, resolved by the "tool" taking the incoming side.
  repo.git("checkout", "-q", "--", "a.txt");
  repo.git("switch", "-q", "-c", "feature");
  repo.commit("a.txt", "line 1\nline 2 from feature\n", "feature change");
  repo.git("switch", "-q", "main");
  repo.commit("a.txt", "line 1\nline 2 from main\n", "main change");
  try {
    repo.git("merge", "feature");
  } catch {
    // Conflicts: expected.
  }
  await page.reload();
  await page.waitForFunction(() => !!window.__e2e);
  await page.evaluate((p) => (window.__e2e.nextDialog = p), repo.path);
  await page.getByRole("button", { name: "Open Repository" }).click();
  await page.getByRole("button", { name: "a.txt" }).first().click();
  await expect(page.getByText("Resolve conflict", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Merge tool" }).click();

  await expect(page.getByText("All conflicts resolved", { exact: true })).toBeVisible();
  expect(repo.read("a.txt")).toBe("line 1\nline 2 from feature\n");
  expect(repo.git("diff", "--name-only", "--diff-filter=U")).toBe("");
});

test("runs commands in the integrated terminal", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a", "first");
  // A plain shell (Settings → Tools): a user's zsh prompt may drop typeahead.
  await page.addInitScript(() => localStorage.setItem("gitferrum-terminal-shell", "/bin/sh"));
  await openRepo(repo);

  await page.locator("[data-terminal-toggle]").click();
  const panel = page.locator("[data-terminal-panel]");
  await expect(panel.locator("[data-terminal-tab]")).toHaveCount(1);
  const term = panel.locator("[data-terminal]:not(.hidden) .xterm");
  await expect(term).toBeVisible();
  await term.click();
  // Wait for the prompt.
  await expect(panel.locator(".xterm-rows")).toContainText(/[$#>]/, { timeout: 20_000 });
  // Started in the repository; arithmetic proves the shell ran it.
  await page.keyboard.type("echo ok-$((40+2)) && git rev-parse --show-toplevel\n");
  await expect(panel.locator(".xterm-rows")).toContainText("ok-42", { timeout: 20_000 });
  await expect(panel.locator(".xterm-rows")).toContainText(repo.name);

  // A second shell, then close both: the panel hides.
  await panel.getByRole("button", { name: "New terminal" }).click();
  await expect(panel.locator("[data-terminal-tab]")).toHaveCount(2);
  for (let i = 0; i < 2; i++) {
    await panel.locator("[data-terminal-tab]").last().hover();
    await panel.getByRole("button", { name: "Close terminal" }).last().click();
  }
  await expect(panel).toHaveCount(0);
  await page.evaluate(() => localStorage.removeItem("gitferrum-terminal-shell"));
});

test("switches to the light theme", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a", "first");
  await openRepo(repo);

  await page.keyboard.press("ControlOrMeta+,");
  const dialog = page.getByRole("dialog", { name: "Settings" });
  await dialog.locator("[data-theme-option='light']").click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  expect(await page.evaluate(() => getComputedStyle(document.body).backgroundColor)).toBe("rgb(255, 255, 255)");

  // Remembered across reloads.
  await page.reload();
  await page.waitForFunction(() => !!window.__e2e);
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await page.evaluate(() => localStorage.removeItem("gitferrum-theme"));
});

test("rebinds a keyboard shortcut", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a", "first");
  await openRepo(repo);

  await page.keyboard.press("ControlOrMeta+,");
  const dialog = page.getByRole("dialog", { name: "Settings" });
  await dialog.getByRole("button", { name: "Shortcuts" }).click();
  const row = dialog.locator("[data-shortcut='palette']");
  await row.getByRole("button").first().click();
  await expect(row).toContainText("Press keys…");
  // Recording: the old shortcut does nothing, the new one is taken.
  await page.keyboard.press("ControlOrMeta+j");
  await expect(row).not.toContainText("Press keys…");
  await dialog.getByRole("button", { name: "Close" }).click();
  await expect(dialog).toHaveCount(0);

  const palette = page.getByPlaceholder("Type a command, branch or commit SHA…");
  await page.keyboard.press("ControlOrMeta+k");
  await expect(palette).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+j");
  await expect(palette).toBeVisible();
  await page.keyboard.press("Escape");

  await page.evaluate(() => localStorage.removeItem("gitferrum-shortcuts"));
});

test("cuts one huge hunk to the line budget until asked", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  const lines = Array.from({ length: 3000 }, (_, i) => `line ${i}`);
  repo.commit("big.txt", lines.join("\n") + "\n", "base");
  repo.write("big.txt", lines.map((l) => `${l} changed`).join("\n") + "\n");
  await openRepo(repo);

  await page.getByRole("button", { name: "big.txt" }).click();
  const hunk = page.locator("[data-hunk]");
  await expect(hunk).toHaveCount(1);
  await expect(page.getByRole("button", { name: "Show all 6000 lines" })).toBeVisible();
  await expect(hunk.locator(".bg-diff-add-bg, .bg-diff-remove-bg")).toHaveCount(2000);
  // Hunk actions still apply to the whole hunk.
  await expect(hunk.getByRole("button", { name: "Stage hunk" })).toBeVisible();

  await page.getByRole("button", { name: "Show all 6000 lines" }).click();
  await expect(hunk.locator(".bg-diff-add-bg, .bg-diff-remove-bg")).toHaveCount(6000, { timeout: 20_000 });
});
