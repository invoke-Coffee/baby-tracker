import { expect, test, type APIRequestContext } from '@playwright/test'
import { ensureChild, origin, signedIn } from './helpers'

let childId: string
test.beforeEach(async ({ request, baseURL }) => {
  childId = await ensureChild(request, baseURL!)
})

async function setWeightUnit(request: APIRequestContext, baseURL: string, weight: 'kg' | 'lb_oz') {
  const s = await (await request.get('/api/v1/settings')).json()
  const res = await request.patch('/api/v1/settings', { headers: origin(baseURL), data: { units: { ...s.units, weight } } })
  expect(res.status()).toBe(200)
}

const newest = async (request: APIRequestContext, type: string) =>
  (await (await request.get(`/api/v1/measurements?child_id=${childId}&type=${type}`)).json()).items[0]

test('a visit logs weight, length and head; the charts show the percentile', async ({ browser, request }) => {
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('link', { name: 'Health' }).click()
  await expect(page.getByRole('heading', { name: 'Growth' })).toBeVisible()
  await page.getByRole('button', { name: 'Add measurements' }).click()
  const sheet = page.locator('dialog[open]')
  await sheet.getByLabel('Weight (kg)').fill('4.23')
  await sheet.getByLabel('Length (cm)').fill('55.2')
  await sheet.getByLabel('Head (cm)').fill('37.9')
  await sheet.getByText('Doctor', { exact: true }).click()
  await sheet.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByText('3 measurements logged')).toBeVisible()

  await expect.poll(async () => (await newest(request, 'weight_g'))?.value).toBe(4230)
  expect((await newest(request, 'length_mm')).value).toBe(552)
  expect((await newest(request, 'head_mm')).source).toBe('doctor')

  const weight = page.getByRole('figure').filter({ has: page.getByRole('heading', { name: 'Weight', exact: true }) })
  await expect(weight.getByText(/^Latest 4\.23 kg on .+: (\d+(st|nd|rd|th) percentile|(below|above) the \d+(st|th) percentile)\.$/)).toBeVisible()
  await expect(page.locator('.chart .recharts-wrapper')).toHaveCount(4)
  await ctx.close()
})

test('weights in pounds and ounces, entered, shown and edited', async ({ browser, request, baseURL }) => {
  await setWeightUnit(request, baseURL!, 'lb_oz')
  try {
    const { ctx, page } = await signedIn(browser)
    await page.getByRole('link', { name: 'Health' }).click()
    await page.getByRole('button', { name: 'Add measurements' }).click()
    const sheet = page.locator('dialog[open]')
    await sheet.getByLabel('lb', { exact: true }).fill('9')
    await sheet.getByLabel('oz', { exact: true }).fill('4')
    await sheet.getByRole('button', { name: 'Save' }).click()
    await expect(page.getByText('Measurement logged')).toBeVisible()
    await expect.poll(async () => (await newest(request, 'weight_g'))?.value).toBe(4196)
    const weight = page.getByRole('figure').filter({ has: page.getByRole('heading', { name: 'Weight', exact: true }) })
    await expect(weight.getByText(/^Latest 9 lb 4 oz on /)).toBeVisible()

    await page.getByRole('link', { name: 'Timeline' }).click()
    await page.getByRole('button', { name: /Weight · 9 lb 4 oz/ }).first().click()
    const edit = page.locator('dialog[open]')
    await expect(edit.getByLabel('lb', { exact: true })).toHaveValue('9')
    await expect(edit.getByLabel('oz', { exact: true })).toHaveValue('4')
    await edit.getByLabel('oz', { exact: true }).fill('6')
    await edit.getByRole('button', { name: 'Save changes' }).click()
    await expect(page.getByRole('button', { name: /Weight · 9 lb 6 oz/ }).first()).toBeVisible()
    expect((await newest(request, 'weight_g')).value).toBe(4252)
    await ctx.close()
  } finally {
    await setWeightUnit(request, baseURL!, 'kg')
  }
})
