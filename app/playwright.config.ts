import { defineConfig, devices } from '@playwright/test';

const webgl = { launchOptions: { args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] } };

export default defineConfig({
  testDir: 'tests/e2e',
  fullyParallel: true,
  workers: process.env.CI ? 2 : 4,
  forbidOnly: !!process.env.CI,
  timeout: 45_000,
  expect: { timeout: 15_000 },
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  use: { locale: 'de-DE', timezoneId: 'Europe/Berlin', trace: 'retain-on-failure', actionTimeout: 8_000, navigationTimeout: 20_000, serviceWorkers: 'block' },
  projects: [
    { name: 'phone', use: { ...devices['Pixel 7'], viewport: { width: 390, height: 844 }, ...webgl } },
    { name: 'desktop', use: { ...devices['Desktop Chrome'], viewport: { width: 1280, height: 800 }, ...webgl } },
    { name: 'iphone', use: { ...devices['iPhone 15'], viewport: { width: 390, height: 844 } } },
  ],
});
