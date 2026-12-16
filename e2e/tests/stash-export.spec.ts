import { readFileSync } from 'node:fs'
import { expect, test, type APIRequestContext } from '@playwright/test'
import { ensureChild, origin, signedIn } from './helpers'

let childId: string
test.beforeEach(async ({ request, baseURL }) => {
  childId = await ensureChild(request, baseURL!)
})

const total = async (request: APIRequestContext) => Number((await (await request.get('/api/v1/milk-stash')).json()).total_ml)

test('the milk stash: pumped milk adds, throwing out and correcting adjust it', async ({ browser, request, baseURL }) => {
  const res = await request.post('/api/v1/pumps', {
    headers: origin(baseURL!),
    data: { started_at: new Date(Date.now() - 30 * 60_000).toISOString(), ended_at: new Date(Date.now() - 10 * 60_000).toISOString(), total_ml: 150 },
  })
  expect(res.status()).toBe(201)
  const start = await total(request)
  const { ctx, page } = await signedIn(browser)
  // The home card shows the stash and opens it.
  const card = page.getByRole('link', { name: /^Milk stash \d/ })
  await expect(card).toContainText(`${start} ml`)
  await card.click()
  await expect(page.getByRole('heading', { name: 'Milk stash' })).toBeVisible()
  await expect(page.locator('.big-number')).toHaveText(`${start} ml`)
  await expect(page.getByText('+150 ml Pumped').first()).toBeVisible()

  await page.getByRole('button', { name: 'Throw out' }).click()
  let sheet = page.locator('dialog[open]')
  await sheet.getByLabel(/Amount thrown out/).fill('40')
  await sheet.getByRole('button', { name: 'Save' }).click()
  await expect(page.locator('.big-number')).toHaveText(`${start - 40} ml`)

  await page.getByRole('button', { name: 'Set the total' }).click()
  sheet = page.locator('dialog[open]')
  await sheet.getByLabel(/really there/).fill('1000')
  await expect(sheet.getByText(`${start - 40 > 1000 ? 'Takes off' : 'Adds'} ${Math.abs(1000 - (start - 40))} ml.`)).toBeVisible()
  await sheet.getByRole('button', { name: 'Save' }).click()
  await expect(page.locator('.big-number')).toHaveText('1000 ml')
  expect(await total(request)).toBe(1000)

  // Undo the correction.
  await page.getByRole('button', { name: /Remove adjustment: Counted/ }).first().click()
  await expect(page.locator('.big-number')).toHaveText(`${start - 40} ml`)

  // The pump sheet links to it too.
  await page.getByRole('link', { name: '← Home' }).click()
  await page.getByRole('button', { name: /^Pump/ }).first().click()
  await expect(page.getByRole('link', { name: `Milk stash: ${start - 40} ml` })).toBeVisible()
  await ctx.close()
})

test('export downloads a zip of CSV files and a JSON file', async ({ browser, request, baseURL }) => {
  // Its own diaper, so the test doesn't depend on another having run first.
  const res = await request.post('/api/v1/diapers', { headers: origin(baseURL!), data: { child_id: childId, kind: 'wet' } })
  expect(res.status()).toBe(201)
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('link', { name: 'Settings' }).click()
  const card = page.locator('#export')
  const [zip] = await Promise.all([page.waitForEvent('download'), card.getByRole('link', { name: 'Spreadsheet (CSV)' }).click()])
  expect(zip.suggestedFilename()).toMatch(/^baby-tracker-\w+-\d{4}-\d{2}-\d{2}\.zip$/)
  const z = readFileSync((await zip.path())!)
  expect(z.subarray(0, 4)).toEqual(Buffer.from('PK\x03\x04', 'latin1'))
  for (const f of ['README.txt', 'diapers.csv', 'feeds.csv', 'test_results.csv', 'documents.csv']) expect(z.includes(Buffer.from(f))).toBe(true)
  // diapers.csv starts with a byte-order mark and its header row.
  expect(z.includes(Buffer.from('\ufefftime,kind,color,consistency,note\n'))).toBe(true)

  const [json] = await Promise.all([page.waitForEvent('download'), card.getByRole('link', { name: 'JSON' }).click()])
  const j = JSON.parse(readFileSync((await json.path())!, 'utf8'))
  expect(Object.keys(j)).toEqual(expect.arrayContaining(['about', 'diapers', 'feeds', 'sleeps', 'pumps', 'doses', 'temperatures', 'measurements', 'test_results']))
  expect(j.diapers.length).toBeGreaterThan(0)
  await ctx.close()
})

test('the visit summary prints on one page, even for a busy, sick 72 hours', async ({ browser, request }) => {
  const { ctx, page } = await signedIn(browser)
  // The real summary first: the page shows what the API says.
  await page.getByRole('link', { name: 'Health' }).click()
  await page.getByRole('link', { name: /Visit summary/ }).click()
  await page.getByText('72 hours').click()
  await expect(page.getByRole('heading', { name: /the last 72 hours/ })).toBeVisible()
  const real = await (await request.get(`/api/v1/children/${childId}/summary?hours=72`)).json()
  await expect(page.getByText(`Wet: ${real.diapers.wet}`)).toBeVisible()
  await expect(page.getByRole('button', { name: 'Print' })).toBeVisible()

  // Then a heavy, fixed 72 hours (the shared test data piles up across runs):
  // three medicines every 4 hours and a temperature every 3 hours.
  const to = Date.now()
  const at = (h: number) => new Date(to - h * 3600_000).toISOString()
  const heavy = {
    ...real,
    hours: 72,
    from: at(72),
    to: at(0),
    feeds: { breast_count: 30, breast_minutes: 540, bottle_count: 12, bottle_drunk_ml: 900, breast_milk_drunk_ml: 600, formula_drunk_ml: 300, longest_gap_minutes: 290 },
    diapers: { wet: 24, dirty: 15, total: 33, warning_colors: ['pale'] },
    sleep: { total_minutes: 2900, longest_minutes: 240, count: 31 },
    doses: ['Acetaminophen (infant)', 'Amoxicillin', 'Vitamin D'].flatMap((medication, i) =>
      Array.from({ length: 18 }, (_, k) => ({ given_at: at(71 - k * 4 - i / 3), medication, dose: 2.5, dose_unit: 'ml' })),
    ),
    temperatures: Array.from({ length: 24 }, (_, k) => ({ taken_at: at(71 - k * 3), temp_cc: 3720 + (k % 7) * 20, method: 'rectal' })),
  }
  await page.route(`**/api/v1/children/${childId}/summary?hours=72`, (r) => r.fulfill({ json: heavy }))
  await page.getByText('24 hours').click()
  await page.getByText('72 hours').click()
  await expect(page.getByText(/Acetaminophen \(infant\): 2\.5 ml × 18 \(/)).toBeVisible()
  for (const format of ['Letter', 'A4']) {
    const pdf = (await page.pdf({ format })).toString('latin1')
    const pages = pdf.match(/\/Type\s*\/Page(?!s)/g) ?? []
    expect(pages.length, format).toBe(1)
  }
  await ctx.close()
})
