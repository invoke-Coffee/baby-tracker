import { expect, test } from '@playwright/test'
import { ensureChild, origin, signedIn, stopTimers } from './helpers'

test.beforeEach(async ({ request, baseURL }) => {
  await stopTimers(request, baseURL!, await ensureChild(request, baseURL!))
})

const banner = (page: import('@playwright/test').Page) => page.getByRole('region', { name: 'Running timers' })

test('a breast feed started on one phone runs on both; switch and stop', async ({ browser }) => {
  const a = await signedIn(browser)
  const b = await signedIn(browser)
  await a.page.getByRole('button', { name: 'Feed' }).click()
  // The sheet opens on the last feed's kind; this test wants the breast tab.
  await a.page.getByRole('tab', { name: 'Breast' }).click()
  await a.page.getByRole('button', { name: /^Left/ }).click()
  await expect(banner(a.page).getByText('Feeding · Left')).toBeVisible()
  await expect(banner(b.page).getByText('Feeding · Left')).toBeVisible({ timeout: 5000 })

  await b.page.getByRole('button', { name: 'Switch' }).click()
  await expect(banner(a.page).getByText('Feeding · Right')).toBeVisible({ timeout: 5000 })

  // B's feed sheet joins the running feed instead of starting a second one.
  await b.page.getByRole('button', { name: 'Feed' }).click()
  await expect(b.page.getByText('A feed is running')).toBeVisible()
  await b.page.getByRole('button', { name: 'Stop feed' }).click()
  await expect(banner(a.page)).toHaveCount(0, { timeout: 5000 })
  await a.page.getByRole('link', { name: 'Timeline' }).click()
  await expect(a.page.getByText(/Breast feed · \d+ min/).first()).toBeVisible()
  await a.ctx.close()
  await b.ctx.close()
})

test('sleep toggles from the home screen, with "fell asleep earlier"', async ({ browser }) => {
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('button', { name: 'Sleep' }).click()
  await expect(banner(page).getByText(/^Sleeping/)).toBeVisible()
  await page.getByRole('button', { name: '10 min earlier' }).click()
  await expect(banner(page).getByLabel('elapsed')).toHaveText(/^1\d:\d\d$/, { timeout: 5000 })
  await expect(page.getByText('Asleep', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'Woke up' }).click()
  await expect(banner(page)).toHaveCount(0)
  await expect(page.getByText('Awake', { exact: true })).toBeVisible()
  await ctx.close()
})

test('a bottle remembers its amount as a preset', async ({ browser }) => {
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('button', { name: 'Feed' }).click()
  await page.getByRole('tab', { name: 'Bottle' }).click()
  await page.getByLabel('Amount prepared (ml)').fill('75')
  await page.getByText('Formula', { exact: true }).click()
  await page.getByRole('button', { name: 'Save bottle' }).click()
  await expect(page.getByText('Bottle of 75 ml logged')).toBeVisible()
  await expect(page.getByText('Bottle 75 ml')).toBeVisible({ timeout: 5000 })
  await page.getByRole('button', { name: 'Feed' }).click()
  await page.getByRole('tab', { name: 'Bottle' }).click()
  await expect(page.getByRole('group', { name: 'Recent amounts' }).getByText('75 ml')).toBeVisible()
  await ctx.close()
})

test('a bottle can hold breast milk and formula together', async ({ browser }) => {
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('button', { name: 'Feed' }).click()
  await page.getByRole('tab', { name: 'Bottle' }).click()
  await page.getByRole('group', { name: 'Milk' }).getByText('Both', { exact: true }).click()
  // Each part has the quick picks too.
  for (const [group, field] of [['Recent breast milk amounts', 'Breast milk (ml)'], ['Recent formula amounts', 'Formula (ml)']]) {
    const chip = page.getByRole('group', { name: group }).locator('label').first()
    const ml = (await chip.textContent())!.replace(' ml', '')
    await chip.click()
    await expect(page.getByLabel(field)).toHaveValue(ml)
  }
  await page.getByLabel('Breast milk (ml)').fill('60')
  await page.getByLabel('Formula (ml)').fill('30')
  await expect(page.getByText('Prepared in all: 90 ml')).toBeVisible()
  await page.getByLabel('Left over (ml)').fill('15')
  await page.getByRole('button', { name: 'Save bottle' }).click()
  await expect(page.getByText('Bottle of 90 ml logged')).toBeVisible()
  // Next time the sheet starts where this one left off.
  await page.getByRole('button', { name: 'Feed' }).click()
  await expect(page.getByRole('tab', { name: 'Bottle' })).toHaveAttribute('aria-selected', 'true')
  await expect(page.getByRole('group', { name: 'Milk' }).getByRole('radio', { name: 'Both' })).toBeChecked()
  await expect(page.getByLabel('Breast milk (ml)')).toHaveValue('60')
  await expect(page.getByLabel('Formula (ml)')).toHaveValue('30')
  await page.locator('dialog[open]').getByRole('button', { name: 'Close' }).click()
  await page.getByRole('link', { name: 'Timeline' }).click()
  const row = page.getByRole('button', { name: 'Bottle · 60 ml breast milk + 30 ml formula (75 ml drunk)' }).first()
  await expect(row).toBeVisible({ timeout: 5000 })
  // Edit it back to formula only.
  await row.click()
  const sheet = page.locator('dialog[open]')
  await expect(sheet.getByLabel('Breast milk (ml)')).toHaveValue('60')
  await sheet.getByRole('group', { name: 'Milk' }).getByText('Formula', { exact: true }).click()
  await sheet.getByLabel('Amount prepared (ml)').fill('90')
  await sheet.getByRole('button', { name: 'Save changes' }).click()
  await expect(page.getByRole('button', { name: 'Bottle · 90 ml formula (75 ml drunk)' }).first()).toBeVisible({ timeout: 5000 })
  await ctx.close()
})

test('a pump stops with amounts', async ({ browser, request }) => {
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('button', { name: 'Pump', exact: true }).click()
  await page.getByRole('button', { name: 'Start pumping' }).click()
  await expect(banner(page).getByText(/^Pumping/)).toBeVisible()
  await page.getByRole('button', { name: 'Stop pump' }).click()
  await page.getByLabel('Left (ml)').fill('60')
  await page.getByLabel('Right (ml)').fill('40')
  await page.getByRole('button', { name: 'Stop and save' }).click()
  await expect(banner(page)).toHaveCount(0, { timeout: 5000 })
  await expect.poll(async () => (await (await request.get('/api/v1/pumps?limit=1')).json()).items[0].right_ml).toBe(40)
  await ctx.close()
})

test('an offline start that loses the race shows the other phone’s timer', async ({ browser, request, baseURL }) => {
  const childId = await ensureChild(request, baseURL!)
  const { ctx, page } = await signedIn(browser)
  await ctx.setOffline(true)
  await page.getByRole('button', { name: 'Sleep' }).click()
  await expect(banner(page).getByText('waiting to send')).toBeVisible()
  // Meanwhile the other phone, online, starts the sleep first.
  const res = await request.post('/api/v1/sleeps/start', {
    headers: origin(baseURL!),
    data: { child_id: childId, started_at: new Date(Date.now() - 20 * 60_000).toISOString() },
  })
  expect(res.status()).toBe(201)
  const theirs = (await res.json()).id
  await ctx.setOffline(false)
  await page.evaluate(() => window.dispatchEvent(new Event('online')))
  await expect(page.getByText('already running on another phone')).toBeVisible({ timeout: 10_000 })
  await expect(banner(page).getByText('waiting to send')).toHaveCount(0)
  await expect(banner(page).getByLabel('elapsed')).toHaveText(/^2\d:\d\d$/)
  const st = await (await request.get(`/api/v1/children/${childId}/status`)).json()
  expect(st.active_timers.map((t: { id: string }) => t.id)).toEqual([theirs])
  await ctx.close()
})
