import { defineConfig } from '@playwright/test';

const url = process.env.SUFE_TEST_URL || 'http://127.0.0.1:1420';

export default defineConfig({
  testDir: './tests',
  testMatch: '**/*.spec.ts',
  workers: 2,
  use: {
    launchOptions: { executablePath: process.env.CHROMIUM_EXECUTABLE_PATH },
    screenshot: 'only-on-failure',
    trace: 'retain-on-failure',
  },
  webServer: process.env.SUFE_TEST_URL ? undefined : {
    command: 'npm run dev -- --host 127.0.0.1',
    url,
    reuseExistingServer: !process.env.CI,
  },
});
