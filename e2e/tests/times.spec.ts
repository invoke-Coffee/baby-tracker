import { expect, test } from '@playwright/test'
import { ensureChild, signedIn } from './helpers'

test('times are picked in 15-minute steps', async ({ browser, request, baseURL }) => {
  const childId = await ensureChild(request, baseURL!)
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('button', { name: 'Diaper' }).click()
  await page.getByRole('button', { name: /Add details/ }).click()
  const time = page.getByRole('combobox', { name: 'When time' })
  // Every quarter hour up to now (none in the future), plus the exact time the form opened with.
  const minutes = await time.locator('option').evaluateAll((os) => os.map((o) => Number((o as HTMLOptionElement).value)))
  const now = await page.evaluate(() => new Date().getHours() * 60 + new Date().getMinutes())
  expect(minutes.filter((m) => m % 15 === 0)).toEqual(Array.from({ length: Math.floor(now / 15) + 1 }, (_, i) => i * 15))
  expect(minutes.length).toBeLessThanOrEqual(Math.floor(now / 15) + 2)
  await page.screenshot({ path: 'test-results/quarter-hours.png' })

  // Midnight today: a quarter hour that is never in the future.
  await time.selectOption('0')
  await page.getByRole('button', { name: 'Save' }).click()
  await expect(page.locator('dialog[open]')).toHaveCount(0)
  const at = async () => (await (await request.get(`/api/v1/diapers?child_id=${childId}&limit=50`)).json()).items.map((d: { at: string }) => d.at)
  await expect
    .poll(async () => (await at()).some((iso: string) => { const d = new Date(iso); return d.getHours() === 0 && d.getMinutes() === 0 && d.getSeconds() === 0 && d.toDateString() === new Date().toDateString() }))
    .toBe(true)
  await ctx.close()
})
