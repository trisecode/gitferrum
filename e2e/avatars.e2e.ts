import { test, expect, commitRow } from "./helpers";

// 1×1 PNG served in place of a real photo.
const PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
  "base64",
);

test("shows initials, and photos only once turned on", async ({ page, makeRepo, openRepo }) => {
  const asked: string[] = [];
  await page.route(/gravatar\.com|githubusercontent\.com|github\.com/, (route) => {
    const url = route.request().url();
    asked.push(url);
    // Gravatar has none for this email; GitHub has one.
    if (url.includes("gravatar")) return route.fulfill({ status: 404 });
    return route.fulfill({ status: 200, contentType: "image/png", body: PNG });
  });

  const repo = makeRepo();
  repo.commit("a.txt", "1\n", "mine");
  repo.write("b.txt", "b\n");
  repo.git("add", ".");
  repo.git("-c", "user.name=Octo Cat", "-c", "user.email=42+octocat@users.noreply.github.com", "commit", "-q", "-m", "from github");
  await openRepo(repo);

  const mine = commitRow(page, "mine").locator("[data-avatar]");
  const github = commitRow(page, "from github").locator("[data-avatar]");
  await expect(mine).toHaveText("EU");
  await expect(github).toHaveText("OC");
  // Off by default: nothing is asked of any service.
  await expect(page.locator("[data-avatar] img")).toHaveCount(0);
  expect(asked).toEqual([]);

  await page.getByRole("button", { name: "Settings" }).click();
  await page.locator("[data-avatars-setting]").check();
  await page.keyboard.press("Escape");

  // GitHub's picture replaces the initials; Gravatar's 404 keeps them.
  await expect(github.locator("img")).toBeVisible();
  await expect(github).toHaveText("");
  await expect(mine).toHaveText("EU");
  await expect.poll(() => asked.some((u) => u.startsWith("https://avatars.githubusercontent.com/u/42?"))).toBe(true);
  const gravatar = asked.find((u) => u.includes("gravatar.com/avatar/"));
  expect(gravatar).toMatch(/\/avatar\/[0-9a-f]{64}\?s=32&d=404$/);
  // Only the hash leaves: never the address itself.
  expect(asked.join(" ")).not.toContain("e2e@example.com");
});
