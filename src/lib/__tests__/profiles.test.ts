import { describe, it, expect } from "vitest";
import {
  activeProfile,
  matchesRemote,
  newProfile,
  normalizeRemoteUrl,
  parseProfiles,
  profileProblem,
  suggestProfile,
  toProfile,
} from "$lib/utils/profiles";
import type { Identity, SavedProfile } from "$lib/types";

const profile = (over: Partial<SavedProfile> = {}): SavedProfile => ({
  ...newProfile(),
  name: "Ada",
  email: "ada@acme.io",
  ...over,
});

describe("normalizeRemoteUrl", () => {
  it.each([
    ["https://github.com/Acme/App.git", "github.com/acme/app"],
    ["git@github.com:acme/app.git", "github.com/acme/app"],
    ["ssh://git@gitlab.acme.io:2222/team/app", "gitlab.acme.io/team/app"],
    ["https://user@bitbucket.org/acme/app/", "bitbucket.org/acme/app"],
    ["github.com/acme", "github.com/acme"],
  ])("%s → %s", (url, out) => {
    expect(normalizeRemoteUrl(url)).toBe(out);
  });
});

describe("matchesRemote", () => {
  it("matches globs against any URL form", () => {
    expect(matchesRemote("git@github.com:acme/app.git", "github.com/acme/*")).toBe(true);
    expect(matchesRemote("https://github.com/acme/app", "github.com/acme/*")).toBe(true);
    expect(matchesRemote("https://github.com/other/app", "github.com/acme/*")).toBe(false);
    expect(matchesRemote("https://gitlab.acme.io/x/y", "*.acme.io/*")).toBe(true);
  });

  it("treats a pattern without * as a prefix of whole path segments", () => {
    expect(matchesRemote("git@github.com:acme/app.git", "github.com/acme")).toBe(true);
    expect(matchesRemote("git@github.com:acme-labs/app.git", "github.com/acme")).toBe(false);
  });

  it("escapes regex characters and ignores empty patterns", () => {
    expect(matchesRemote("https://githubXcom/acme/app", "github.com/*")).toBe(false);
    expect(matchesRemote("https://github.com/acme/app", "  ")).toBe(false);
  });
});

describe("suggestProfile", () => {
  const work = profile({ id: "w", remotePatterns: ["github.com/acme/*"] });
  const home = profile({ id: "h", remotePatterns: ["github.com/ada/*"] });

  it("picks the first profile with a matching remote", () => {
    expect(suggestProfile([work, home], ["https://github.com/ada/dots.git"])?.id).toBe("h");
    expect(suggestProfile([work, home], ["git@github.com:acme/api.git"])?.id).toBe("w");
  });

  it("returns null when nothing matches", () => {
    expect(suggestProfile([work, home], ["https://example.com/x"])).toBeNull();
    expect(suggestProfile([work], [])).toBeNull();
  });
});

describe("activeProfile", () => {
  const identity: Identity = {
    name: "Ada",
    email: "ADA@acme.io",
    signing_key: "ABC",
    signing_format: null,
    sign_commits: true,
    sign_tags: false,
    ssh_command: null,
    local_keys: [],
  };

  it("matches on name, e-mail (any case) and key", () => {
    const p = profile({ id: "a", signingKey: "ABC" });
    expect(activeProfile([profile({ id: "b" }), p], identity)?.id).toBe("a");
    expect(activeProfile([profile({ id: "b" })], identity)).toBeNull();
    expect(activeProfile([p], null)).toBeNull();
  });
});

describe("profile validation and conversion", () => {
  it("reports what is missing", () => {
    expect(profileProblem(profile({ name: " " }))).toBe("name");
    expect(profileProblem(profile({ email: "nope" }))).toBe("email");
    expect(profileProblem(profile({ sign: true, signingKey: "" }))).toBe("key");
    expect(profileProblem(profile({ sign: true, signingKey: "K" }))).toBeNull();
  });

  it("toProfile trims and blanks empty keys", () => {
    const p = toProfile(profile({ name: " Ada ", signingKey: "  ", sshKey: " ~/.ssh/k " }));
    expect(p).toEqual({
      name: "Ada",
      email: "ada@acme.io",
      signingKey: null,
      signingFormat: null,
      sign: false,
      sshKey: "~/.ssh/k",
    });
    expect(Object.keys(p)).not.toContain("remotePatterns");
  });

  it("parseProfiles drops malformed entries and fills defaults", () => {
    const raw = JSON.stringify([{ id: "x", name: "A", email: "a@b.c" }, { name: "no id" }, 3]);
    const out = parseProfiles(raw);
    expect(out).toHaveLength(1);
    expect(out[0].remotePatterns).toEqual([]);
    expect(out[0].sign).toBe(false);
    expect(parseProfiles("not json")).toEqual([]);
    expect(parseProfiles(null)).toEqual([]);
  });
});
