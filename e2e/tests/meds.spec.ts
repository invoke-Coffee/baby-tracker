import { expect, test, type APIRequestContext } from '@playwright/test'
import { ensureChild, origin, signedIn } from './helpers'

let childId: string
test.beforeEach(async ({ request, baseURL }) => {
  childId = await ensureChild(request, baseURL!)
})

const strip = (page: import('@playwright/test').Page) => page.getByRole('region', { name: 'Status' })

async function setTempUnit(request: APIRequestContext, baseURL: string, temperature: 'c' | 'f') {
  const s = await (await request.get('/api/v1/settings')).json()
  const res = await request.patch('/api/v1/settings', { headers: origin(baseURL), data: { units: { ...s.units, temperature } } })
  expect(res.status()).toBe(200)
}

test('vitamin D shows done for today once given', async ({ browser }) => {
  const { ctx, page } = await signedIn(browser)
  await expect(strip(page).getByText(/^Vitamin D: (done|not yet) today$/)).toBeVisible()
  await page.getByRole('button', { name: 'Meds & temperature' }).click()
  await page.getByRole('button', { name: /^Give( anyway)? 1 drop of Vitamin D$/ }).click()
  await expect(page.getByText('Vitamin D: 1 drop logged')).toBeVisible()
  await expect(strip(page).getByText('Vitamin D: done today')).toBeVisible({ timeout: 5000 })
  await ctx.close()
})

test('a dose inside the minimum gap warns, and is saved anyway', async ({ browser, request }) => {
  const { ctx, page } = await signedIn(browser)
  const name = `Test syrup ${Date.now()}`
  await page.getByRole('link', { name: 'Settings' }).click()
  const card = page.locator('#medicines')
  await card.getByRole('button', { name: 'Add a medicine' }).click()
  await card.getByLabel('Name').fill(name)
  await card.getByLabel('Dose', { exact: true }).fill('2.5')
  await card.getByLabel('Unit').fill('ml')
  await card.getByLabel(/hours apart/).fill('4')
  await card.getByRole('button', { name: 'Add medicine' }).click()
  await expect(card.getByRole('listitem').filter({ hasText: name }).getByText('2.5 ml · at least 4 h apart')).toBeVisible()

  await page.getByRole('link', { name: 'Home' }).click()
  await page.getByRole('button', { name: 'Meds & temperature' }).click()
  await page.getByRole('button', { name: `Give 2.5 ml of ${name}` }).click()
  await expect(strip(page).getByText(new RegExp(`^${name} .* · next dose after \\d{1,2}:\\d\\d`))).toBeVisible({ timeout: 5000 })

  // The second dose: a warning, not a block.
  await page.getByRole('button', { name: 'Meds & temperature' }).click()
  await expect(page.locator('li.med').filter({ hasText: name }).getByText(/Next dose after \d{1,2}:\d\d.*warning only/)).toBeVisible()
  await page.getByRole('button', { name: `Give anyway 2.5 ml of ${name}` }).click()
  await expect
    .poll(async () => {
      const med = (await (await request.get(`/api/v1/medications?child_id=${childId}`)).json()).find((m: { name: string }) => m.name === name)
      const doses = (await (await request.get(`/api/v1/medication-doses?child_id=${childId}&limit=200`)).json()).items
      return doses.filter((d: { medication_id: string }) => d.medication_id === med.id).length
    })
    .toBe(2)
  await page.getByRole('link', { name: 'Timeline' }).click()
  await expect(page.getByText(`${name} · 2.5 ml`)).toHaveCount(2)

  // Archive it so later runs start clean; old doses keep their name.
  await page.getByRole('link', { name: 'Settings' }).click()
  await card.getByRole('listitem').filter({ hasText: name }).getByRole('button', { name: 'Archive' }).click()
  await expect(card.getByText(/^Archived/)).toBeVisible()
  await page.getByRole('link', { name: 'Timeline' }).click()
  await expect(page.getByText(`${name} · 2.5 ml`)).toHaveCount(2)
  await ctx.close()
})

test('temperatures in °F round-trip and edit at tenths', async ({ browser, request, baseURL }) => {
  await setTempUnit(request, baseURL!, 'f')
  try {
    const { ctx, page } = await signedIn(browser)
    await page.getByRole('button', { name: 'Meds & temperature' }).click()
    await page.getByRole('button', { name: 'Log a temperature' }).click()
    await page.getByLabel('Temperature (°F)').fill('100.3')
    await page.getByText('Rectal', { exact: true }).click()
    await page.getByRole('button', { name: 'Save', exact: true }).click()
    await expect(page.getByText('Temperature 100.3 °F logged')).toBeVisible()
    await expect(strip(page).getByText(/^100\.3 °F (at|yesterday) \d/)).toBeVisible({ timeout: 5000 })

    await page.getByRole('link', { name: 'Timeline' }).click()
    const entry = page.getByRole('button', { name: /Temperature · 100\.3 °F · Rectal/ }).first()
    await entry.click()
    const field = page.getByLabel('Temperature (°F)')
    await expect(field).toHaveValue('100.3')
    await field.fill('98.7')
    await page.getByRole('button', { name: 'Save changes' }).click()
    await expect(page.getByRole('button', { name: /Temperature · 98\.7 °F · Rectal/ }).first()).toBeVisible()
    await ctx.close()
  } finally {
    await setTempUnit(request, baseURL!, 'c')
  }
})
