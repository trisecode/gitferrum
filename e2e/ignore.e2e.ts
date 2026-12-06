import { test, expect } from "./helpers";

test("ignores a new file, its extension, a pattern, and a tracked file", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "a\n", "base");
  repo.commit("secret.env", "KEY=1\n", "oops");
  repo.git("rm", "-q", "--cached", "a.txt");
  repo.git("commit", "-q", "-m", "keep a.txt out");
  repo.write("debug.log", "x\n");
  repo.write("other.log", "x\n");
  repo.write("notes.md", "n\n");
  repo.write("a.txt", "a\n");
  await openRepo(repo);

  const file = (name: string) => page.getByRole("button", { name, exact: true });
  const menu = async (name: string) => {
    await page.locator("label", { hasText: name }).first().click({ button: "right" });
  };

  // Every .log file at once.
  await menu("debug.log");
  await page.getByRole("button", { name: "Ignore all .log files" }).click();
  await expect(page.getByText("Added *.log to .gitignore")).toBeVisible();
  await expect(page.locator("label", { hasText: "other.log" })).toHaveCount(0);
  expect(repo.read(".gitignore")).toBe("*.log\n");

  // One file.
  await menu("notes.md");
  await page.getByRole("button", { name: "Ignore this file" }).click();
  await expect(page.locator("label", { hasText: "notes.md" })).toHaveCount(0);
  expect(repo.read(".gitignore")).toBe("*.log\n/notes.md\n");

  // A pattern, edited from the one offered.
  await menu("a.txt");
  await page.getByRole("button", { name: "Ignore with a pattern…" }).click();
  const dialog = page.getByRole("dialog", { name: "Add to .gitignore" });
  const input = dialog.getByLabel("Pattern");
  await expect(input).toHaveValue("/a.txt");
  await input.fill("*.txt");
  await dialog.getByRole("button", { name: "Ignore" }).click();
  await expect(page.locator("label", { hasText: "a.txt" })).toHaveCount(0);
  expect(repo.read(".gitignore")).toBe("*.log\n/notes.md\n*.txt\n");

  // A tracked file: stop tracking it, keep it on disk.
  repo.write("secret.env", "KEY=2\n");
  await expect(file("secret.env")).toBeVisible();
  await file("secret.env").click({ button: "right" });
  await page.getByRole("button", { name: "Stop tracking and ignore" }).click();
  await expect(page.getByText(/Ignored \/secret.env/)).toBeVisible();
  expect(repo.read("secret.env")).toBe("KEY=2\n");
  expect(repo.status()).toContain("D  secret.env");
  expect(repo.read(".gitignore")).toContain("/secret.env\n");
});
