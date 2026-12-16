import { expect, test } from '@playwright/test'
import { ensureChild, origin, signedIn } from './helpers'

const ALL_ON = { milk_stash: true, medications: true, milestones: true, breastfeeding: true, bottles: true, pumping: true, sleep: true, diapers: true, baths: true }

test.beforeEach(async ({ request, baseURL }) => {
  await ensureChild(request, baseURL!)
  await request.patch('/api/v1/settings', { headers: origin(baseURL!), data: { features: ALL_ON } })
})
test.afterEach(async ({ request, baseURL }) => {
  await request.patch('/api/v1/settings', { headers: origin(baseURL!), data: { features: ALL_ON } })
})

test('a bath logged from Home shows as the last bath and on the timeline', async ({ browser }) => {
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('button', { name: 'Bath', exact: true }).click()
  await page.getByRole('button', { name: 'Bathed now' }).click()
  await expect(page.getByText('Bath logged')).toBeVisible()
  const card = page.getByRole('region', { name: 'Status' }).locator('.stat', { hasText: 'Last bath' })
  await expect(card).toContainText('just now')
  await expect(card).not.toContainText('waiting to send')

  // An earlier bath, with a note, from the form.
  await page.getByRole('button', { name: 'Bath', exact: true }).click()
  await page.getByRole('button', { name: 'Earlier, or add a note' }).click()
  await page.locator('dialog[open]').getByLabel('Note').fill('Hair washed')
  await page.getByRole('button', { name: 'Save bath' }).click()
  await expect(page.getByText('Bath logged')).toBeVisible()

  await page.getByRole('link', { name: 'Timeline' }).click()
  await expect(page.getByText('Hair washed').first()).toBeVisible()
  await ctx.close()
})

test('switching baths off hides the button and the card', async ({ browser, request, baseURL }) => {
  await request.patch('/api/v1/settings', { headers: origin(baseURL!), data: { features: { ...ALL_ON, baths: false } } })
  const { ctx, page } = await signedIn(browser)
  await expect(page.locator('.quick').getByRole('button', { name: 'Diaper' })).toBeVisible()
  await expect(page.locator('.quick').getByRole('button', { name: 'Bath', exact: true })).toHaveCount(0)
  await expect(page.getByRole('region', { name: 'Status' }).getByText('Last bath')).toHaveCount(0)
  await ctx.close()
})
