import { expect, test } from '@playwright/test'
import { diaperCount, ensureChild, signedIn } from './helpers'

test('a diaper logged on one phone shows on the other within 2 seconds', async ({ browser, request, baseURL }) => {
  await ensureChild(request, baseURL!)
  const a = await signedIn(browser)
  const b = await signedIn(browser)
  await b.page.goto('/timeline')
  await expect(b.page.getByRole('heading', { name: 'Timeline' })).toBeVisible()
  const before = await b.page.locator('.entry').count()

  await a.page.goto('/')
  await a.page.getByRole('button', { name: 'Diaper' }).click()
  await a.page.getByRole('button', { name: 'Both' }).click()
  await expect(a.page.getByText('Wet and dirty diaper logged')).toBeVisible()

  await expect(b.page.locator('.entry')).toHaveCount(before + 1, { timeout: 2000 })
  await expect(b.page.locator('.entry').first()).toContainText('Wet and dirty diaper')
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

  // Reload while offline: the queue lives in IndexedDB, not in memory.
  await ctx.setOffline(false)
  await page.route('**/api/v1/diapers', (r) => r.abort('internetdisconnected'))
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
  const origin = { Origin: new URL(baseURL!).origin }
  const res = await request.post('/api/v1/diapers', { headers: origin, data: { child_id: childId, kind: 'wet', note: 'e2e edit me' } })
  const d = await res.json()
  const { ctx, page } = await signedIn(browser)
  await page.goto('/timeline')
  await page.locator('.entry', { hasText: 'e2e edit me' }).click()

  // Someone else edits it first.
  await request.patch(`/api/v1/diapers/${d.id}`, { headers: origin, data: { updated_at: d.updated_at, note: 'e2e changed elsewhere' } })
  await page.getByText('Dirty', { exact: true }).click()
  await page.getByRole('button', { name: 'Save changes' }).click()
  await expect(page.getByText('Someone changed this on another phone')).toBeVisible()
  await expect(page.locator('textarea')).toHaveValue('e2e changed elsewhere')
  await page.getByRole('button', { name: 'Save changes' }).click()
  await expect(page.locator('.entry', { hasText: 'e2e changed elsewhere' })).toContainText('Wet diaper')

  await page.locator('.entry', { hasText: 'e2e changed elsewhere' }).click()
  await page.getByRole('button', { name: 'Delete' }).click()
  await expect(page.getByText('Diaper deleted')).toBeVisible()
  await expect(page.locator('.entry', { hasText: 'e2e changed elsewhere' })).toHaveCount(0)
  await page.goto('/settings')
  await expect(page.getByRole('heading', { name: 'Recently deleted' })).toBeVisible()
  await page.locator('li', { hasText: 'Wet diaper' }).getByRole('button', { name: 'Restore' }).first().click()
  await page.goto('/timeline')
  await expect(page.locator('.entry', { hasText: 'e2e changed elsewhere' })).toHaveCount(1)
  await ctx.close()
})
