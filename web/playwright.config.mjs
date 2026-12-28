import { defineConfig, devices } from "@playwright/test";

const baseURL = process.env.E2E_BASE_URL;
if (!baseURL) {
  throw new Error("Run `node scripts/e2e.mjs`, which starts the server these tests need.");
}

export default defineConfig({
  testDir: "e2e",
  outputDir: "test-results",
  fullyParallel: true,
  forbidOnly: true,
  retries: 0,
  reporter: "list",
  use: { baseURL, trace: "retain-on-failure" },
  // The only browser before v0. See docs/decisions.md.
  projects: [{ name: "chromium", use: devices["Desktop Chrome"] }],
});
