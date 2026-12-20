import { defineConfig } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const creds = JSON.parse(readFileSync(process.env.EPICCMS_TEST_CREDENTIALS ?? resolve(__dirname, '../../var/demo-credentials.json'), 'utf8'));
const token = creds.tokens.atelierDelivery as string;
// Framework examples (F6): built beforehand, see examples/*/README.md.
const example = (name: string, port: number, command: string, env: Record<string, string>) => ({
  command, url: `http://localhost:${port}/`, reuseExistingServer: true, cwd: `../../examples/${name}`,
  env: { ...env, PORT: String(port), NEXT_TELEMETRY_DISABLED: '1', ASTRO_TELEMETRY_DISABLED: '1' }, timeout: 120_000,
});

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
    baseURL: process.env.EPICCMS_TEST_URL ?? 'http://localhost:8080',
    viewport: { width: 1440, height: 900 },
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  webServer: process.env.EPICCMS_TEST_URL ? [] : [
    { command: 'node examples/demo-site/server.mjs', url: 'http://localhost:4000/', reuseExistingServer: true, cwd: '../..' },
    { command: 'node examples/demo-ssr/server.mjs', url: 'http://localhost:4100/', reuseExistingServer: true, cwd: '../..' },
    example('next', 4200, 'npx next start -p 4200', { EPICCMS_DELIVERY_TOKEN: token }),
    example('nuxt', 4300, 'node .output/server/index.mjs', { NUXT_EPICCMS_DELIVERY_TOKEN: token }),
    example('astro', 4400, 'node dist/server/entry.mjs', { EPICCMS_DELIVERY_TOKEN: token, HOST: 'localhost' }),
    example('symfony', 4500, 'docker compose up', { EPICCMS_DELIVERY_TOKEN: token }),
  ],
});
