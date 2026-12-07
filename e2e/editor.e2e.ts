import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { test, expect, commitRow } from "./helpers";

test("edits a changed file in the app and keeps its line endings", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("app.ts", "const a = 1;\r\nexport default a;\r\n", "base");
  repo.write("app.ts", "const a = 2;\r\nexport default a;\r\n");
  await openRepo(repo);

  await page.getByRole("button", { name: "app.ts", exact: true }).click({ button: "right" });
  await page.getByRole("button", { name: "Edit file" }).click();
  const editor = page.locator("[data-file-editor='app.ts']");
  await expect(editor.locator(".cm-content")).toContainText("const a = 2;");
  // TypeScript gets colors.
  await expect(editor.locator(".tok-keyword").first()).toHaveText("const");

  await editor.locator(".cm-line").first().click();
  await page.keyboard.press("End");
  await page.keyboard.type(" // two");
  await expect(editor.locator("[data-editor-dirty]")).toBeVisible();
  await page.keyboard.press("ControlOrMeta+f");
  await page.keyboard.type("default");
  await page.keyboard.press("Escape");
  await expect(editor.locator(".cm-search")).toHaveCount(0);
  await expect(editor).toBeVisible();
  await page.keyboard.press("ControlOrMeta+s");
  await expect(page.getByText("Saved app.ts")).toBeVisible();
  await expect(editor.locator("[data-editor-dirty]")).toHaveCount(0);
  expect(repo.read("app.ts")).toBe("const a = 2; // two\r\nexport default a;\r\n");
});

test("finds a file from the palette and keeps unsaved edits until reverted", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  mkdirSync(join(repo.path, "docs"));
  repo.commit("docs/guide.md", "# Guide\n", "base");
  repo.commit("README.md", "hi\n", "readme");
  await openRepo(repo);

  await page.keyboard.press("ControlOrMeta+p");
  await page.getByPlaceholder("Search a file to edit…").fill("guide");
  await expect(page.getByRole("option", { name: "docs/guide.md" })).toBeVisible();
  await page.keyboard.press("Enter");
  const editor = page.locator("[data-file-editor='docs/guide.md']");
  await expect(editor.locator(".cm-content")).toContainText("# Guide");

  await editor.locator(".cm-line").last().click();
  await page.keyboard.press("End");
  await page.keyboard.type(" (draft)");
  // Looking at a commit and coming back keeps what was typed.
  await commitRow(page, "readme").click();
  await expect(editor).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+p");
  await page.getByPlaceholder("Search a file to edit…").fill("guide");
  await expect(page.getByRole("option", { name: "docs/guide.md" })).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(editor.locator(".cm-content")).toContainText("# Guide (draft)");
  await expect(editor.locator("[data-editor-restored]")).toBeVisible();
  expect(repo.read("docs/guide.md")).toBe("# Guide\n");

  // Revert throws the edits away.
  await editor.locator("[data-editor-revert]").click();
  await expect(editor.locator(".cm-content")).toHaveText("# Guide");
  await expect(editor.locator("[data-editor-dirty]")).toHaveCount(0);
});

test("does not overwrite a file changed on disk unless told to", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "base");
  await openRepo(repo);

  await page.keyboard.press("ControlOrMeta+p");
  await page.getByPlaceholder("Search a file to edit…").fill("a.txt");
  await expect(page.getByRole("option", { name: "a.txt" })).toBeVisible();
  await page.keyboard.press("Enter");
  const editor = page.locator("[data-file-editor='a.txt']");
  await editor.locator(".cm-line").first().click();
  await page.keyboard.press("End");
  await page.keyboard.type(" mine");
  repo.write("a.txt", "theirs, a longer line\n");

  await editor.locator("[data-editor-save]").click();
  await expect(editor.locator("[data-editor-disk-changed]")).toBeVisible();
  expect(repo.read("a.txt")).toBe("theirs, a longer line\n");
  await editor.locator("[data-editor-overwrite]").click();
  await expect(page.getByText("Saved a.txt")).toBeVisible();
  expect(repo.read("a.txt")).toBe("one mine\n");
});

test("creates a new file in a new folder", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a\n", "base");
  await openRepo(repo);

  await page.locator("[data-new-file]").click();
  await page.getByLabel("Path in the repository").fill("notes/todo.md");
  await page.getByRole("button", { name: "Create" }).click();
  const editor = page.locator("[data-file-editor='notes/todo.md']");
  await expect(editor.getByText("new file")).toBeVisible();
  await editor.locator(".cm-content").click();
  await page.keyboard.type("- write tests");
  await editor.locator("[data-editor-save]").click();
  await expect(page.getByText("Saved notes/todo.md")).toBeVisible();
  expect(repo.read("notes/todo.md")).toBe("- write tests");
  await expect(editor.getByText("new file")).toHaveCount(0);
  expect(repo.status()).toBe("?? notes/");
});
