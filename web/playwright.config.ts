import "./scripts/contract.ts";
import { existsSync } from "node:fs";
import { defineConfig } from "@playwright/test";

const chrome = [
  "/Applications/Google Chrome.app",
  "/opt/google/chrome/chrome",
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
].some(existsSync);

// Without Chrome, a browser is looked for inside node_modules. Get it there with
// PLAYWRIGHT_BROWSERS_PATH=0 pnpm exec playwright install chromium
if (!chrome) process.env.PLAYWRIGHT_BROWSERS_PATH ??= "0";

/**
 * Of a test that failed. scripts/failed-pages.mjs keeps it. The trace has the steps, their times and the console. With the network, pictures
 * and the page of every step too, 759 tests took 22 to 26 % longer at GitHub, and so 3 to 6 %, where whole runs of `main` differ by 4 %.
 * Without the files that a test attaches, because everybody can read a trace of GitHub's computers.
 */
const recording = { screenshot: "only-on-failure", trace: { mode: "retain-on-failure", screenshots: false, snapshots: false, sources: false, attachments: false } } as const;

export default defineConfig({
  testDir: "tests/browser",
  outputDir: "test-results",
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  timeout: 20_000,
  expect: { timeout: 4_000 },
  reporter: "list",
  use: { ...(chrome ? { channel: "chrome" } : {}), locale: "en-GB", ...recording, reuseContext: true },
  projects: [
    { name: "desktop", use: { viewport: { width: 1280, height: 800 } } },
    { name: "phone", use: { viewport: { width: 360, height: 740 }, hasTouch: true }, testIgnore: "notices.spec.ts", // They look the same there.
      grepInvert: /a change during the tap \(keyboard\)/ }, // A key does the same there.
  ],
});
