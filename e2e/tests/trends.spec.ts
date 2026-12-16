import { expect, test } from '@playwright/test'
import { signedIn } from './helpers'

test('trends load lazily and switch ranges', async ({ browser }) => {
  const { ctx, page } = await signedIn(browser)
  const chunks: string[] = []
  page.on('request', (r) => r.url().includes('/assets/Trends-') && chunks.push(r.url()))
  // Home doesn't load the charts.
  await expect(page.getByRole('button', { name: 'Feed', exact: true })).toBeVisible()
  expect(chunks).toEqual([])

  await page.getByRole('link', { name: 'Trends' }).click()
  await expect(page.getByRole('heading', { name: 'Trends' })).toBeVisible()
  expect(chunks).toHaveLength(1)
  for (const t of ['Sleep', 'Longest sleep', 'Feed times', 'Time between feeds', 'Intake', 'Diapers', 'Pumping'])
    await expect(page.getByRole('heading', { name: t, exact: true })).toBeVisible()
  await expect(page.getByText(/^Average .* a day\.$/).first()).toBeVisible()
  // The milk stash chart shows when that feature is on.
  const stashOn = (await (await page.request.get('/api/v1/settings')).json()).features.milk_stash
  await expect(page.locator('.chart .recharts-wrapper')).toHaveCount(stashOn ? 8 : 7)

  const seven = page.getByRole('heading', { name: 'Diapers', exact: true }).locator('xpath=..').locator('p')
  await expect(page.locator('.recharts-bar-rectangle').first()).toBeVisible()
  await page.getByRole('button', { name: '30 days' }).click()
  await expect(page.getByRole('button', { name: '30 days' })).toHaveAttribute('aria-pressed', 'true')
  await expect(seven).toHaveText(/Average .* a day\./)
  await page.getByRole('button', { name: 'All time' }).click()
  await expect(page.getByRole('button', { name: 'All time' })).toHaveAttribute('aria-pressed', 'true')
  await ctx.close()
})
