import { expect, type APIRequestContext, type Browser, type BrowserContext, type Page } from '@playwright/test'

export const ADMIN = process.env.ADMIN_USERNAME ?? 'admin'
export const PASSWORD = process.env.ADMIN_PASSWORD ?? 'local admin pw'
/** Session saved by global-setup.ts. */
export const STATE = '.auth/state.json'

/** A browser context with the shared session, on Home. */
export async function signedIn(browser: Browser): Promise<{ ctx: BrowserContext; page: Page }> {
  const ctx = await browser.newContext({ storageState: STATE })
  const page = await ctx.newPage()
  await page.goto('/')
  await expect(page.getByRole('navigation', { name: 'Main' })).toBeVisible()
  return { ctx, page }
}

export function origin(baseURL: string) {
  return { Origin: new URL(baseURL).origin }
}

/** Make sure there's a child; returns its id. `request` carries the shared session. */
export async function ensureChild(request: APIRequestContext, baseURL: string): Promise<string> {
  const children = await (await request.get('/api/v1/children')).json()
  if (children.length) return children[0].id
  const res = await request.post('/api/v1/children', {
    headers: origin(baseURL),
    data: { name: 'Robin', born_at: '2026-11-01T04:30:00Z', sex: 'female', gestational_age_days: 275 },
  })
  expect(res.status()).toBe(201)
  return (await res.json()).id
}

/** Every live diaper for the child, following the pages (the shared test data piles up). */
export async function diaperCount(request: APIRequestContext, childId: string): Promise<number> {
  let n = 0
  let cursor: string | null = null
  do {
    const q: string = cursor ? `&cursor=${encodeURIComponent(cursor)}` : ''
    const page: { items: unknown[]; next_cursor: string | null } = await (await request.get(`/api/v1/diapers?child_id=${childId}&limit=200${q}`)).json()
    n += page.items.length
    cursor = page.next_cursor
  } while (cursor)
  return n
}

/** Stop every running timer (sleep, feed, pump) so a test starts clean. */
export async function stopTimers(request: APIRequestContext, baseURL: string, childId: string) {
  const st = await (await request.get(`/api/v1/children/${childId}/status`)).json()
  const path = { sleep: 'sleeps', feed: 'feeds', pump: 'pumps' } as Record<string, string>
  for (const t of st.active_timers) {
    await request.post(`/api/v1/${path[t.type]}/${t.id}/stop`, { headers: origin(baseURL), data: {} })
  }
}
