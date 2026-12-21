import { defineConfig, devices } from '@playwright/test';
import base from './playwright.config';

// The same journeys on Firefox and WebKit (Safari's engine), and touch on a phone and a tablet:
// npx playwright test -c tests/e2e/playwright.browsers.config.ts --project=firefox
export default defineConfig({
  ...base,
  reporter: 'list',
  projects: [
    { name: 'firefox', use: { browserName: 'firefox' } },
    { name: 'webkit', use: { browserName: 'webkit' } },
    { name: 'iphone', testMatch: /touch\.spec\.ts/, use: { ...devices['iPhone 15'] } },
    { name: 'ipad', testMatch: /touch\.spec\.ts/, use: { ...devices['iPad Pro 11 landscape'] } },
  ],
});
