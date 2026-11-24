import { defineConfig } from '@playwright/test'
import { STATE } from './tests/helpers'

// Runs against a running stack: BASE_URL (default http://localhost:18080),
// with ADMIN_USERNAME / ADMIN_PASSWORD for its first admin.
export default defineConfig({
  testDir: './tests',
  timeout: 30_000,
  workers: 1,
  reporter: [['list']],
  globalSetup: './global-setup.ts',
  use: {
    baseURL: process.env.BASE_URL ?? 'http://localhost:18080',
    storageState: STATE,
    trace: 'retain-on-failure',
  },
})
