import { defineConfig, devices } from "@playwright/test";

const baseURL = process.env.E2E_BASE_URL;
if (!baseURL) {
  throw new Error("Run `node scripts/e2e.mjs`, which starts the server these tests need.");
}

const browsers = {
  chromium: devices["Desktop Chrome"],
  firefox: devices["Desktop Firefox"],
  webkit: devices["Desktop Safari"],
};

export default defineConfig({
  testDir: "e2e",
  outputDir: "test-results",
  fullyParallel: true,
  forbidOnly: true,
  retries: 0,
  reporter: "list",
  use: { baseURL, trace: "retain-on-failure" },
  projects: Object.entries(browsers).flatMap(([browser, device]) =>
    ["light", "dark"].map((colorScheme) => ({
      name: `${browser}-${colorScheme}`,
      use: { ...device, colorScheme },
    })),
  ),
});
