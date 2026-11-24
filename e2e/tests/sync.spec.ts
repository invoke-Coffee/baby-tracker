import { expect, test } from '@playwright/test'
import { ADMIN, PASSWORD, diaperCount, ensureChild, origin, signedIn } from './helpers'

test('a diaper logged on one phone shows on the other within 2 seconds', async ({ browser, request, baseURL }) => {
  const childId = await ensureChild(request, baseURL!)
  const before = (await (await request.get(`/api/v1/diapers?child_id=${childId}&limit=1`)).json()).items[0]?.id
  const a = await signedIn(browser)
  const b = await signedIn(browser)
  await b.page.goto('/timeline')
  await expect(b.page.getByRole('heading', { name: 'Timeline' })).toBeVisible()

  await a.page.goto('/')
  await a.page.getByRole('button', { name: 'Diaper' }).click()
  await a.page.getByRole('button', { name: 'Both' }).click()
  await expect(a.page.getByText('Wet and dirty diaper logged')).toBeVisible()
  // Once the server has it, the newest diaper is this one.
  const latest = async () => (await (await request.get(`/api/v1/diapers?child_id=${childId}&limit=1`)).json()).items[0]?.id
  await expect.poll(latest).not.toBe(before)
  const id = await latest()
  await expect(b.page.locator(`[data-id="${id}"]`)).toContainText('Wet and dirty diaper', { timeout: 2000 })
  await a.ctx.close()
  await b.ctx.close()
})

test('offline taps are queued and sent once, in order, when back online', async ({ browser, request, baseURL }) => {
  const childId = await ensureChild(request, baseURL!)
  const start = await diaperCount(request, childId)
  const { ctx, page } = await signedIn(browser)
  await expect(page.getByRole('button', { name: 'Diaper' })).toBeVisible()

  await ctx.setOffline(true)
  for (const kind of ['Wet', 'Dirty', 'Wet']) {
    await page.getByRole('button', { name: 'Diaper' }).click()
    await page.getByRole('button', { name: kind, exact: true }).click()
  }
  await expect(page.getByRole('status').filter({ hasText: '3 entries waiting to send' })).toBeVisible()
  await expect(page.getByText('waiting to send').first()).toBeVisible()
  expect(await diaperCount(request, childId)).toBe(start)

  // Reload with the API still unreachable: the queue lives in IndexedDB, not in memory.
  // Block it before going back online, because that fires 'online' and flushes.
  await page.route('**/api/v1/diapers', (r) => r.abort('internetdisconnected'))
  await ctx.setOffline(false)
  await page.reload()
  await expect(page.getByText('3 entries waiting to send')).toBeVisible()
  await page.unroute('**/api/v1/diapers')
  await page.evaluate(() => window.dispatchEvent(new Event('online')))

  await expect.poll(() => diaperCount(request, childId), { timeout: 10_000 }).toBe(start + 3)
  await expect(page.getByText('waiting to send')).toHaveCount(0)
  await ctx.close()
})

test('undo removes the entry', async ({ browser, request, baseURL }) => {
  const childId = await ensureChild(request, baseURL!)
  const start = await diaperCount(request, childId)
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('button', { name: 'Diaper' }).click()
  await page.getByRole('button', { name: 'Dirty', exact: true }).click()
  await page.getByRole('button', { name: 'Undo' }).click()
  await page.waitForTimeout(1500)
  expect(await diaperCount(request, childId)).toBe(start)
  await ctx.close()
})

test('edit, conflict and delete from the timeline', async ({ browser, request, baseURL }) => {
  const childId = await ensureChild(request, baseURL!)
  const run = Date.now().toString(36)
  const [mine, theirs] = [`edit me ${run}`, `changed elsewhere ${run}`]
  const res = await request.post('/api/v1/diapers', { headers: origin(baseURL!), data: { child_id: childId, kind: 'wet', note: mine } })
  const d = await res.json()
  const { ctx, page } = await signedIn(browser)
  await page.goto('/timeline')
  await page.locator('.entry', { hasText: mine }).click()

  // Someone else edits it first.
  await request.patch(`/api/v1/diapers/${d.id}`, { headers: origin(baseURL!), data: { updated_at: d.updated_at, note: theirs } })
  await page.getByText('Dirty', { exact: true }).click()
  await page.getByRole('button', { name: 'Save changes' }).click()
  await expect(page.getByText('Someone changed this on another phone')).toBeVisible()
  await expect(page.locator('textarea')).toHaveValue(theirs)
  await page.getByRole('button', { name: 'Save changes' }).click()
  await expect(page.locator('.entry', { hasText: theirs })).toContainText('Wet diaper')

  await page.locator('.entry', { hasText: theirs }).click()
  await page.getByRole('button', { name: 'Delete' }).click()
  await expect(page.getByText('Diaper deleted')).toBeVisible()
  await expect(page.locator('.entry', { hasText: theirs })).toHaveCount(0)
  await page.goto('/settings')
  await expect(page.getByRole('heading', { name: 'Recently deleted' })).toBeVisible()
  await page.locator('li', { hasText: theirs }).getByRole('button', { name: 'Restore' }).click()
  await page.goto('/timeline')
  await expect(page.locator('.entry', { hasText: theirs })).toHaveCount(1)
  await ctx.close()
})

test('signing in through the form', async ({ browser }) => {
  const ctx = await browser.newContext({ storageState: { cookies: [], origins: [] } })
  const page = await ctx.newPage()
  await page.goto('/')
  await page.waitForURL('**/login')
  await page.fill('#username', ADMIN)
  await page.fill('#password', PASSWORD)
  await page.click('button[type=submit]')
  await expect(page.getByRole('navigation', { name: 'Main' })).toBeVisible()
  await ctx.close()
})
