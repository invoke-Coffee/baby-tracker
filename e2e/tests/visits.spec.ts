import { expect, test } from '@playwright/test'
import { ensureChild, origin, signedIn } from './helpers'

let childId: string
test.beforeEach(async ({ request, baseURL }) => {
  childId = await ensureChild(request, baseURL!)
})

test('a visit gathers its measurements and test results', async ({ browser, request }) => {
  const reason = `Check-up ${Date.now()}`
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('link', { name: 'Health' }).click()
  await page.getByRole('button', { name: 'Add visit' }).click()
  let sheet = page.locator('dialog[open]')
  await sheet.getByLabel('Doctor or clinic').fill('Dr. Lee')
  await sheet.getByLabel('Reason').fill(reason)
  await sheet.getByRole('button', { name: 'Save visit' }).click()
  await expect(page.getByRole('heading', { name: reason })).toBeVisible()
  await expect(page.getByText(/· Dr\. Lee$/)).toBeVisible()

  // A weight from the visit: the doctor's, linked to it.
  const measurements = page.locator('section.card').filter({ has: page.getByRole('heading', { name: 'Measurements' }) })
  await measurements.getByRole('button', { name: 'Add' }).click()
  sheet = page.locator('dialog[open]')
  await sheet.getByLabel('Weight (kg)').fill('4.4')
  await sheet.getByRole('button', { name: 'Save' }).click()
  await expect(measurements.getByText(/Weight · 4\.4 kg/)).toBeVisible()

  // Bilirubin, by skin meter.
  const tests = page.locator('section.card').filter({ has: page.getByRole('heading', { name: 'Test results' }) })
  await tests.getByRole('button', { name: 'Add' }).click()
  sheet = page.locator('dialog[open]')
  await sheet.getByLabel('Test').selectOption({ label: 'Bilirubin' })
  await sheet.getByLabel(/^Bilirubin/).fill('185')
  await sheet.getByText('TcB (skin)').click()
  await sheet.getByRole('button', { name: 'Save' }).click()
  await expect(tests.getByText(/^Bilirubin · 185 µmol\/L · at \d+ h$/)).toBeVisible()

  const visitId = page.url().split('/').pop()!
  const hub = await (await request.get(`/api/v1/appointments/${visitId}`)).json()
  expect(hub.measurements[0].source).toBe('doctor')
  expect(hub.test_results[0].method).toBe('TcB (skin)')
  expect(hub.test_results[0].child_id).toBe(childId)

  // The test's page reads it against age in hours and says why.
  await page.getByRole('link', { name: '← Health' }).click()
  await page.getByRole('link', { name: /^Bilirubin · 185/ }).click()
  await expect(page.getByText(/read it with your doctor/)).toBeVisible()
  await expect(page.locator('.chart .recharts-wrapper')).toHaveCount(1)
  await ctx.close()
})

test('a hearing screen is pass or not passed per ear; a lab range is shaded', async ({ browser, request, baseURL }) => {
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('link', { name: 'Health' }).click()
  await page.getByRole('button', { name: 'Add result' }).click()
  const sheet = page.locator('dialog[open]')
  await sheet.getByLabel('Test').selectOption({ label: 'Hearing screen' })
  const save = sheet.getByRole('button', { name: 'Save' })
  await expect(save).toBeDisabled()
  await sheet.getByRole('group', { name: 'Left ear' }).getByText('Pass', { exact: true }).click()
  await expect(save).toBeDisabled()
  await sheet.getByRole('group', { name: 'Right ear' }).getByText('Not passed').click()
  await save.click()
  await expect(page.getByRole('link', { name: /Hearing screen · Left ear pass, Right ear not passed/ })).toBeVisible()

  // Enter the lab's range for haemoglobin in Settings, then a result outside it.
  await page.getByRole('link', { name: 'Settings' }).click()
  const card = page.locator('#tests')
  const hb = (await (await request.get('/api/v1/test-types')).json()).find((t: { key: string }) => t.key === 'hemoglobin')
  await card.getByRole('button', { name: `Edit ${hb.name}` }).click()
  await card.getByLabel('Normal from').fill('140')
  await card.getByLabel('to', { exact: true }).fill('220')
  await card.getByRole('button', { name: 'Save test' }).click()
  await expect(card.getByText(/140–220/)).toBeVisible()
  const res = await request.post(`/api/v1/children/${childId}/test-results`, {
    headers: origin(baseURL!),
    data: { test_type_id: hb.id, taken_at: new Date().toISOString(), values: [{ reading_key: hb.readings[0].key, numeric_value: 120 }] },
  })
  expect(res.status()).toBe(201)
  await page.goto(`/health/tests/${hb.id}`)
  await expect(page.getByText(/normal range 140 to 220 \(shaded\); \d+ outside it/)).toBeVisible()
  await ctx.close()
})
