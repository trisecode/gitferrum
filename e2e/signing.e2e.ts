import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test, expect, commitRow, type Repo } from "./helpers";

/** SSH signing set up in the repository itself, with a fresh key that git trusts. */
function enableSshSigning(repo: Repo) {
  const key = join(repo.path, ".git", "e2e_signing_key");
  execFileSync("ssh-keygen", ["-q", "-t", "ed25519", "-N", "", "-C", "e2e", "-f", key]);
  const pub = readFileSync(`${key}.pub`, "utf8").trim();
  const allowed = join(repo.path, ".git", "allowed_signers");
  execFileSync("sh", ["-c", `printf '%s\\n' "$1" > "$2"`, "sh", `e2e@example.com namespaces="git" ${pub}`, allowed]);
  repo.git("config", "gpg.format", "ssh");
  repo.git("config", "user.signingkey", `${key}.pub`);
  repo.git("config", "gpg.ssh.allowedSignersFile", allowed);
  repo.git("config", "commit.gpgsign", "true");
}

const sigStatus = (repo: Repo, rev = "HEAD") => repo.git("log", "-1", "--format=%G?", rev);

test("shows signed commits and verifies them", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "unsigned base");
  enableSshSigning(repo);
  repo.commit("a.txt", "two\n", "signed work");
  expect(sigStatus(repo)).toBe("G");

  await openRepo(repo);
  await expect(commitRow(page, "signed work").locator("[data-signed]")).toBeVisible();
  await expect(commitRow(page, "unsigned base").locator("[data-signed]")).toHaveCount(0);

  await commitRow(page, "signed work").click();
  await expect(page.locator('[data-signature="G"]')).toContainText("Good signature");
});

test("the sign toggle follows commit.gpgsign and can be turned off", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "base");
  enableSshSigning(repo);
  repo.write("a.txt", "two\n");

  await openRepo(repo);
  const toggle = page.locator("aside [data-sign-toggle]");
  await expect(toggle).toBeChecked();

  // Off: this one commit goes out unsigned even though config says sign.
  await toggle.uncheck();
  await page.getByRole("button", { name: "Select all" }).click();
  await page.getByPlaceholder("Commit message...").fill("plain commit");
  await page.getByRole("button", { name: "Commit", exact: true }).click();
  await expect(commitRow(page, "plain commit")).toBeVisible();
  expect(sigStatus(repo)).toBe("N");
  await expect(commitRow(page, "plain commit").locator("[data-signed]")).toHaveCount(0);

  repo.write("a.txt", "three\n");
  await expect(page.getByRole("button", { name: "a.txt" })).toBeVisible();
  await toggle.check();
  await page.getByRole("button", { name: "Select all" }).click();
  await page.getByPlaceholder("Commit message...").fill("signed commit");
  await page.getByRole("button", { name: "Commit", exact: true }).click();
  await expect(commitRow(page, "signed commit").locator("[data-signed]")).toBeVisible();
  expect(sigStatus(repo)).toBe("G");
});

test("suggests a profile by remote and applies it to the repository", async ({ page, makeRepo, openRepo }) => {
  const repo = makeRepo();
  repo.commit("a.txt", "one\n", "base");
  repo.git("remote", "add", "origin", "git@github.com:acme/app.git");

  const work = {
    id: "work",
    label: "Work",
    name: "Ada Work",
    email: "ada@acme.io",
    signingKey: null,
    signingFormat: null,
    sign: false,
    sshKey: null,
    remotePatterns: ["github.com/acme/*"],
  };
  await page.addInitScript((p) => {
    localStorage.setItem("gitferrum-profiles", JSON.stringify([p]));
    localStorage.removeItem("gitferrum-profile-dismissed");
  }, work);

  await openRepo(repo);
  const suggestion = page.locator("[data-profile-suggestion]");
  await expect(suggestion).toBeVisible();
  await suggestion.getByRole("button", { name: "Use it" }).click();

  await expect(page.locator("[data-identity]")).toContainText("Work");
  await expect(suggestion).toHaveCount(0);
  expect(repo.git("config", "--local", "user.email")).toBe("ada@acme.io");
  expect(repo.git("config", "--local", "user.name")).toBe("Ada Work");

  // Back to the global identity: the repository's own settings go away.
  await page.locator("[data-identity]").click();
  await page.getByRole("menuitem", { name: "Use global identity" }).click();
  await expect(page.locator("[data-identity]")).not.toContainText("Work");
  expect(() => repo.git("config", "--local", "user.email")).toThrow();
});
