import { defineConfig, devices } from "@playwright/test";
import { tmpdir } from "node:os";
import { join } from "node:path";

/**
 * End-to-end tests: the real frontend (Vite, VITE_E2E=1) in Chromium, with
 * Tauri's IPC sent to the real Rust commands through the e2e bridge
 * (src-tauri/src/e2e.rs). Ports differ from `pnpm tauri dev` (1420) so both
 * can run at once.
 */
const BRIDGE_PORT = 1431;
const APP_PORT = 1430;
export const BRIDGE_URL = `http://127.0.0.1:${BRIDGE_PORT}`;
/** Stand-in for the GitHub / GitLab / Bitbucket APIs (e2e/forge.e2e.ts). */
export const FORGE_PORT = 1432;
/** Stand-in for the Anthropic Messages API (e2e/ai.e2e.ts). */
export const AI_PORT = 1433;
/** Stands in for ~/.ssh (e2e/ssh-keys.e2e.ts). */
export const SSH_DIR = join(tmpdir(), "gitferrum-e2e-ssh");

export default defineConfig({
  testDir: "e2e",
  testMatch: "**/*.e2e.ts",
  // Tests share one backend (open repositories): run them one at a time.
  workers: 1,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [["list"], ["html", { open: "never" }]] : "list",
  timeout: 30_000,
  expect: { timeout: 10_000 },
  use: {
    baseURL: `http://localhost:${APP_PORT}`,
    locale: "en-US",
    viewport: { width: 1400, height: 900 },
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"], viewport: { width: 1400, height: 900 } } }],
  webServer: [
    {
      command: `cargo run --manifest-path src-tauri/Cargo.toml --features e2e --bin e2e_bridge -- 127.0.0.1:${BRIDGE_PORT}`,
      url: `${BRIDGE_URL}/health`,
      // The first build compiles the whole backend.
      timeout: 15 * 60_000,
      reuseExistingServer: !process.env.CI,
      stdout: "ignore",
      // Test repositories use local paths as submodule URLs, which git
      // refuses by default since 2.38.1.
      env: {
        GIT_CONFIG_COUNT: "1",
        GIT_CONFIG_KEY_0: "protocol.file.allow",
        GIT_CONFIG_VALUE_0: "always",
        // Hosting-service API calls go to the local mock, with a fixed token.
        GITFERRUM_FORGE_API: `http://127.0.0.1:${FORGE_PORT}`,
        GITFERRUM_FORGE_TOKEN: "test",
        // Claude requests go to a local mock, with a fixed key.
        GITFERRUM_AI_API: `http://127.0.0.1:${AI_PORT}`,
        GITFERRUM_AI_KEY: "test-key",
        // SSH keys are made and listed in a scratch folder, never ~/.ssh.
        GITFERRUM_SSH_DIR: SSH_DIR,
        // Jira / Linear / Azure DevOps calls go to the same local mock port.
        GITFERRUM_TRACKER_API: `http://127.0.0.1:${FORGE_PORT}`,
      },
    },
    {
      command: `pnpm exec vite --port ${APP_PORT}`,
      url: `http://localhost:${APP_PORT}`,
      env: { VITE_E2E: "1", E2E_BRIDGE: BRIDGE_URL },
      timeout: 60_000,
      reuseExistingServer: !process.env.CI,
    },
  ],
});
