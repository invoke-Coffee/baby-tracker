import { defineConfig } from '@playwright/test'

// Runs against a running stack: BASE_URL (default http://localhost:18080),
// with ADMIN_USERNAME / ADMIN_PASSWORD for its first admin.
export default defineConfig({
  testDir: './tests',
  timeout: 30_000,
  workers: 1,
  reporter: [['list']],
  use: { baseURL: process.env.BASE_URL ?? 'http://localhost:18080', trace: 'retain-on-failure' },
})
