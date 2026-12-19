import { defineConfig } from '@playwright/test';

// Acceptance tests against a real stack: EpicCMS (PostgreSQL, RustFS, Redis) seeded with
// `epiccms seed-demo`, plus the two demo client sites. See docs/recette/RAPPORT.md.
export default defineConfig({
  testDir: '.',
  testMatch: /.*\.spec\.ts/,
  timeout: 90_000,
  expect: { timeout: 10_000 },
  workers: 1,
  fullyParallel: false,
  retries: 0,
  reporter: [['list'], ['json', { outputFile: '../../docs/recette/playwright-results.json' }]],
  outputDir: '../../test-results',
  use: {
    baseURL: 'http://localhost:8080',
    viewport: { width: 1440, height: 900 },
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  webServer: [
    { command: 'node examples/demo-site/server.mjs', url: 'http://localhost:4000/', reuseExistingServer: true, cwd: '../..' },
    { command: 'node examples/demo-ssr/server.mjs', url: 'http://localhost:4100/', reuseExistingServer: true, cwd: '../..' },
  ],
});
