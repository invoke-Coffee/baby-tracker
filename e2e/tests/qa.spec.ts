// Regressions from the 0.23.0 QA pass that only show in the browser.
import { expect, test, type Browser, type Page } from '@playwright/test'
import { ensureChild, origin, STATE } from './helpers'

let childId: string
test.beforeEach(async ({ request, baseURL }) => {
  childId = await ensureChild(request, baseURL!)
})

/** A phone-width context with the shared session. */
async function phone(browser: Browser) {
  const ctx = await browser.newContext({ storageState: STATE, viewport: { width: 390, height: 844 } })
  return { ctx, page: await ctx.newPage() }
}

const pageWidth = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth)

test('nothing is wider than a phone: settings, chips in sheets, a long word in a note', async ({ browser, request, baseURL }) => {
  const word = `https://example.com/${'x'.repeat(200)}`
  const res = await request.post('/api/v1/diapers', { headers: origin(baseURL!), data: { child_id: childId, kind: 'dirty', color: 'yellow', note: word } })
  expect(res.status()).toBe(201)
  const { ctx, page } = await phone(browser)

  await page.goto('/settings')
  await expect(page.getByRole('heading', { name: 'Household settings' })).toBeVisible()
  expect(await pageWidth(page)).toBeLessThanOrEqual(390)

  await page.goto('/timeline')
  const row = page.locator('button.entry', { hasText: 'x'.repeat(20) }).first()
  await expect(row).toBeVisible()
  expect(await pageWidth(page)).toBeLessThanOrEqual(390)

  await row.click()
  const sheet = page.getByRole('dialog', { name: 'Edit diaper' })
  await expect(sheet).toBeVisible()
  const body = sheet.locator('.sheet-body')
  expect(await body.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0)
  await ctx.close()
})

test('a stash change on the timeline opens a sheet that says what it is', async ({ browser, request, baseURL }) => {
  const reason = `qa stash ${Date.now()}`
  const res = await request.post('/api/v1/milk-stash/adjust', { headers: origin(baseURL!), data: { delta_ml: 40, reason } })
  expect(res.status()).toBe(201)
  const { ctx, page } = await phone(browser)
  await page.goto('/timeline')
  await page.locator('button.entry', { hasText: reason }).click()
  const sheet = page.getByRole('dialog', { name: 'Milk stash change' })
  await expect(sheet).toBeVisible()
  await sheet.getByRole('button', { name: 'Delete' }).click()
  await expect(page.getByText('Stash change deleted')).toBeVisible()
  await ctx.close()
})

test('wet after dirty drops the stool colour', async ({ browser }) => {
  const { ctx, page } = await phone(browser)
  const note = `qa wet ${Date.now()}`
  await page.goto('/')
  await page.getByRole('button', { name: 'Diaper', exact: true }).click()
  const sheet = page.getByRole('dialog', { name: 'Diaper' })
  await sheet.getByRole('button', { name: /more|details|note/i }).first().click()
  await sheet.getByText('Dirty', { exact: true }).click()
  await sheet.getByLabel('Yellow').evaluate((e) => (e as HTMLInputElement).click())
  await sheet.getByText('Wet', { exact: true }).click()
  await sheet.getByLabel('Note').fill(note)
  await sheet.getByRole('button', { name: /save/i }).click()
  await page.goto('/timeline')
  await expect(page.locator('button.entry', { hasText: note })).toContainText('Wet diaper')
  await expect(page.locator('button.entry', { hasText: note })).not.toContainText('yellow')
  await ctx.close()
})

test('"Add past sleep" opens blank each time', async ({ browser }) => {
  const { ctx, page } = await phone(browser)
  await page.goto('/timeline')
  await page.getByRole('button', { name: 'Add past sleep' }).click()
  const sheet = page.getByRole('dialog', { name: 'Add past sleep' })
  await sheet.getByLabel('Note').fill(`qa nap ${Date.now()}`)
  await sheet.getByRole('button', { name: 'Save sleep' }).click()
  await expect(sheet).toBeHidden()
  await page.getByRole('button', { name: 'Add past sleep' }).click()
  await expect(sheet.getByLabel('Note')).toHaveValue('')
  await ctx.close()
})

test('the visit summary gives each dose amount', async ({ browser, request, baseURL }) => {
  const name = `Acet ${Date.now()}`
  const med = await request.post('/api/v1/medications', { headers: origin(baseURL!), data: { child_id: childId, name, dose: 1.25, dose_unit: 'ml', daily: false } })
  expect(med.status()).toBe(201)
  const id = (await med.json()).id
  for (const dose of [1.25, 2.5]) {
    const d = await request.post('/api/v1/medication-doses', { headers: origin(baseURL!), data: { medication_id: id, dose } })
    expect(d.status()).toBe(201)
  }
  const { ctx, page } = await phone(browser)
  await page.goto('/health/summary')
  const line = page.locator('li', { hasText: name })
  await expect(line).toContainText('1.25 ml × 1')
  await expect(line).toContainText('2.5 ml × 1')
  await ctx.close()
})
