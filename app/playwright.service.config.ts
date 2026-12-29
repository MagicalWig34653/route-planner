// Accounts and server pages against the real service. Needs `cargo build -p route-planner`, `npm run build`,
// and the MariaDB and S3 stand-in that the tests of the service use (see crates/server/tests/common).
import { defineConfig } from '@playwright/test';
import base from './playwright.config';

export default defineConfig({
  ...base,
  testDir: 'tests/service',
  timeout: 90_000,
  // The runners draw the map without a graphics card; meanwhile a click can wait long.
  use: { ...base.use, actionTimeout: process.env.CI ? 20_000 : 8_000 },
  // Virtual passkeys only exist in Chromium.
  projects: base.projects!.filter((project) => project.name !== 'iphone'),
});
