import { request, type FullConfig } from '@playwright/test'
import { ADMIN, PASSWORD, STATE } from './tests/helpers'

// Sign in once. Logins count against the per-IP limit (20 per 5 minutes),
// so the tests share this session instead of each signing in.
export default async function globalSetup(config: FullConfig) {
  const baseURL = config.projects[0].use.baseURL!
  const ctx = await request.newContext({ baseURL })
  const res = await ctx.post('/api/v1/auth/login', {
    data: { username: ADMIN, password: PASSWORD },
    headers: { Origin: new URL(baseURL).origin },
  })
  if (!res.ok()) throw new Error(`login failed: ${res.status()} ${await res.text()}`)
  await ctx.storageState({ path: STATE })
  await ctx.dispose()
}
