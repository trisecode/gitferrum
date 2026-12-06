import { describe, it, expect } from "vitest";
import { initials, hueFor, githubAvatarUrl, gravatarUrl, photoUrl } from "$lib/utils/avatar";

describe("avatars", () => {
  it("takes initials from the name, or the email", () => {
    expect(initials("Ada Lovelace")).toBe("AL");
    expect(initials("grace")).toBe("G");
    expect(initials("José María de la Peña")).toBe("JP");
    expect(initials("deini_resendiz")).toBe("DR");
    expect(initials("", "zoe@example.com")).toBe("Z");
    expect(initials("  ")).toBe("?");
  });

  it("gives each email a color of its own", () => {
    expect(hueFor("A@x.com ")).toBe(hueFor("a@x.com"));
    expect(hueFor("a@x.com")).not.toBe(hueFor("b@x.com"));
    expect(hueFor("a@x.com")).toBeGreaterThanOrEqual(0);
    expect(hueFor("a@x.com")).toBeLessThan(360);
  });

  it("finds GitHub pictures from no-reply addresses", () => {
    expect(githubAvatarUrl("123+octo@users.noreply.github.com", 40)).toBe("https://avatars.githubusercontent.com/u/123?s=40&v=4");
    expect(githubAvatarUrl("octo@users.noreply.github.com", 40)).toBe("https://github.com/octo.png?size=40");
    expect(githubAvatarUrl("octo@github.com", 40)).toBeNull();
  });

  it("sends Gravatar only a hash of the email", async () => {
    // SHA-256 of "test@example.com", as Gravatar documents it.
    expect(await gravatarUrl(" Test@Example.com ", 32)).toBe(
      "https://gravatar.com/avatar/973dfe463ec85785f5f95af5ba3906eedb2d931c24e69824a89ea65dba4e813b?s=32&d=404",
    );
    expect(await photoUrl("not an email", 32)).toBeNull();
  });
});
