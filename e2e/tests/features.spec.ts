import { expect, test, type APIRequestContext } from '@playwright/test'
import { ensureChild, origin, signedIn, stopTimers } from './helpers'

const ALL_ON = { milk_stash: true, medications: true, milestones: true, breastfeeding: true, bottles: true, pumping: true, sleep: true, diapers: true, baths: true }

async function features(request: APIRequestContext, baseURL: string, f: Partial<typeof ALL_ON>) {
  const res = await request.patch('/api/v1/settings', { headers: origin(baseURL), data: { features: { ...ALL_ON, ...f } } })
  expect(res.status()).toBe(200)
}

let childId = ''
test.beforeEach(async ({ request, baseURL }) => {
  childId = await ensureChild(request, baseURL!)
  await stopTimers(request, baseURL!, childId)
  await features(request, baseURL!, {})
})
test.afterEach(async ({ request, baseURL }) => {
  await stopTimers(request, baseURL!, childId)
  await features(request, baseURL!, {})
})

test('Home shows when someone last pumped', async ({ browser, request, baseURL }) => {
  // Newer than any pump the shared test data already has.
  const at = new Date(Date.now() - 20_000).toISOString()
  const res = await request.post('/api/v1/pumps', {
    headers: origin(baseURL!),
    data: { started_at: at, ended_at: new Date().toISOString(), left_ml: 70, right_ml: 55 },
  })
  expect(res.status()).toBe(201)
  const { ctx, page } = await signedIn(browser)
  const card = page.getByRole('region', { name: 'Status' }).locator('.stat', { hasText: 'Last pumped' })
  await expect(card).toContainText('just now')
  await expect(card).toContainText('125 ml')

  // A running pump shows as pumping now.
  await page.getByRole('button', { name: 'Pump', exact: true }).click()
  await page.getByRole('button', { name: 'Start pumping' }).click()
  await expect(page.getByRole('region', { name: 'Status' }).locator('.stat', { hasText: /^Pumping/ })).toContainText('started')
  await ctx.close()
})

test('switching features off in Settings hides their buttons, cards and charts', async ({ browser, request, baseURL }) => {
  const { ctx, page } = await signedIn(browser)
  await page.goto('/settings')
  const track = page.getByRole('group', { name: 'What you track' })
  await track.getByLabel(/^Pumping/).uncheck()
  await expect(track.getByLabel(/^Milk stash/)).toBeDisabled()
  await track.getByLabel(/^Sleep/).uncheck()
  await track.getByLabel(/^Breastfeeding/).uncheck()
  await page.getByRole('button', { name: 'Save household settings' }).click()
  await expect(page.getByText('Saved.')).toBeVisible()
  await expect
    .poll(async () => (await (await request.get('/api/v1/settings')).json()).features)
    .toMatchObject({ pumping: false, sleep: false, breastfeeding: false, bottles: true, diapers: true })

  await page.getByRole('link', { name: 'Home' }).click()
  const quick = page.locator('.quick')
  await expect(quick.getByRole('button', { name: 'Diaper' })).toBeVisible()
  await expect(quick.getByRole('button', { name: 'Pump' })).toHaveCount(0)
  await expect(quick.getByRole('button', { name: 'Sleep' })).toHaveCount(0)
  const strip = page.getByRole('region', { name: 'Status' })
  await expect(strip.getByText('Last pumped')).toHaveCount(0)
  await expect(strip.getByText('Milk stash')).toHaveCount(0)
  await expect(strip.getByText(/^(Awake|Asleep)$/)).toHaveCount(0)

  // Only bottles: the feed sheet has no tabs and opens on the bottle form.
  await quick.getByRole('button', { name: 'Feed' }).click()
  const sheet = page.locator('dialog[open]')
  await expect(sheet.getByRole('tablist')).toHaveCount(0)
  await expect(sheet.getByRole('button', { name: 'Save bottle' })).toBeVisible()
  await page.keyboard.press('Escape')

  await page.getByRole('link', { name: 'Trends' }).click()
  await expect(page.getByRole('heading', { name: 'Intake' })).toBeVisible()
  for (const gone of ['Sleep', 'Longest sleep', 'Pumping', 'Milk stash']) await expect(page.getByRole('heading', { name: gone, exact: true })).toHaveCount(0)
  await expect(page.getByRole('heading', { name: 'Diapers' })).toBeVisible()
  await ctx.close()
})
