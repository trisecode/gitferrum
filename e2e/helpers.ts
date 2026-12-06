import { test as base, expect, type Page } from "@playwright/test";
import { execFileSync } from "node:child_process";
import { mkdtempSync, realpathSync, rmSync, writeFileSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { BRIDGE_URL } from "../playwright.config";

/** A throwaway git repository on disk. */
export class Repo {
  readonly path: string;

  constructor() {
    // Real path: macOS hands out /var/... which is a link to /private/var/...
    this.path = realpathSync(mkdtempSync(join(tmpdir(), "gitferrum-e2e-")));
    this.git("init", "-q", "-b", "main");
    this.git("config", "user.name", "E2E User");
    this.git("config", "user.email", "e2e@example.com");
    this.git("config", "commit.gpgsign", "false");
  }

  get name() {
    return basename(this.path);
  }

  git(...args: string[]): string {
    return execFileSync("git", args, { cwd: this.path, encoding: "utf8" }).trim();
  }

  write(file: string, content: string) {
    writeFileSync(join(this.path, file), content);
  }

  read(file: string) {
    return readFileSync(join(this.path, file), "utf8");
  }

  commit(file: string, content: string, message: string) {
    this.write(file, content);
    this.git("add", file);
    this.git("commit", "-q", "-m", message);
  }

  /** Commit subjects, newest first. */
  log(rev = "HEAD"): string[] {
    return this.git("log", "--format=%s", rev).split("\n").filter(Boolean);
  }

  head(): string {
    return this.git("rev-parse", "--abbrev-ref", "HEAD");
  }

  status(): string {
    return this.git("status", "--porcelain");
  }

  remove() {
    rmSync(this.path, { recursive: true, force: true });
  }
}

type Fixtures = {
  /** Fresh repositories, deleted after the test. */
  makeRepo: () => Repo;
  /** Open a repository in the app through the folder picker. */
  openRepo: (repo: Repo) => Promise<void>;
};

export const test = base.extend<Fixtures>({
  makeRepo: async ({}, use) => {
    const repos: Repo[] = [];
    await use(() => {
      const r = new Repo();
      repos.push(r);
      return r;
    });
    for (const r of repos) r.remove();
  },
  openRepo: async ({ page, request }, use) => {
    // Close whatever the previous test left open in the backend.
    await request.post(`${BRIDGE_URL}/reset`);
    await use(async (repo: Repo) => {
      await page.goto("/");
      // The bridge sets window.__e2e as the app starts: wait for it.
      await page.waitForFunction(() => !!window.__e2e);
      await page.evaluate((p) => (window.__e2e.nextDialog = p), repo.path);
      await page.getByRole("button", { name: "Open Repository" }).click();
      // Loaded once the graph shows its first commit.
      await expect(page.locator("[data-commit-row]").first()).toBeVisible();
    });
  },
});

export { expect };

/** The commit graph row for a subject (matched as a whole word, so short
 *  subjects are not confused with hex in a short SHA). */
export function commitRow(page: Page, subject: string) {
  const escaped = subject.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return page.locator("[data-commit-row]").filter({ hasText: new RegExp(`(^|\\s)${escaped}(\\s|$)`) });
}
