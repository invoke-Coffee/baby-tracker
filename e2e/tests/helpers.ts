import { expect, type APIRequestContext, type Browser, type BrowserContext, type Page } from '@playwright/test'

export const ADMIN = process.env.ADMIN_USERNAME ?? 'admin'
export const PASSWORD = process.env.ADMIN_PASSWORD ?? 'local admin pw'

/** A signed-in browser context on Home. */
export async function signedIn(browser: Browser): Promise<{ ctx: BrowserContext; page: Page }> {
  const ctx = await browser.newContext()
  const page = await ctx.newPage()
  await page.goto('/login')
  await page.fill('#username', ADMIN)
  await page.fill('#password', PASSWORD)
  await page.click('button[type=submit]')
  await page.waitForURL((u) => !u.pathname.startsWith('/login'))
  return { ctx, page }
}

/** Make sure there's a child; returns its id. */
export async function ensureChild(request: APIRequestContext, baseURL: string): Promise<string> {
  const headers = { Origin: new URL(baseURL).origin }
  const login = await request.post('/api/v1/auth/login', { data: { username: ADMIN, password: PASSWORD }, headers })
  expect(login.ok()).toBeTruthy()
  const children = await (await request.get('/api/v1/children')).json()
  if (children.length) return children[0].id
  const res = await request.post('/api/v1/children', {
    headers,
    data: { name: 'Robin', born_at: '2026-11-01T04:30:00Z', sex: 'female', gestational_age_days: 275 },
  })
  expect(res.status()).toBe(201)
  return (await res.json()).id
}

export async function diaperCount(request: APIRequestContext, childId: string): Promise<number> {
  const page = await (await request.get(`/api/v1/diapers?child_id=${childId}&limit=200`)).json()
  return page.items.length
}
