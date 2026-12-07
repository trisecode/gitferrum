import { describe, it, expect } from "vitest";
import { freeKeyName, sshErrorCode, sshHosts } from "$lib/utils/sshkeys";
import type { SshKey } from "$lib/types";

const key = (name: string) => ({ name }) as SshKey;

describe("ssh keys", () => {
  it("offers the open repositories' hosts first, once", () => {
    expect(sshHosts(["gitlab.acme.io", "github.com"])).toEqual(["gitlab.acme.io", "github.com", "gitlab.com", "bitbucket.org"]);
    expect(sshHosts([])).toEqual(["github.com", "gitlab.com", "bitbucket.org"]);
  });

  it("picks a free file name", () => {
    expect(freeKeyName([], "ed25519")).toBe("id_ed25519");
    expect(freeKeyName([key("id_ed25519"), key("id_ed25519_2")], "ed25519")).toBe("id_ed25519_3");
    expect(freeKeyName([key("id_ed25519")], "rsa")).toBe("id_rsa");
  });

  it("recognizes the backend's codes", () => {
    expect(sshErrorCode("ssh-exists")).toBe("exists");
    expect(sshErrorCode("ssh-key-in-use")).toBe("in-use");
    expect(sshErrorCode("ssh-key-scope")).toBe("scope");
    expect(sshErrorCode("ssh-key-unknown-host")).toBe("unknown-host");
    expect(sshErrorCode("ssh-keygen-missing")).toBe("keygen-missing");
    expect(sshErrorCode("ssh-missing")).toBe("missing");
    expect(sshErrorCode("Git error: GitHub: boom [500]")).toBeNull();
  });
});
