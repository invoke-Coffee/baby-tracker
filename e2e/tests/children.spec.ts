// A second child: added in Settings, picked at the top of every page.
import { expect, test } from '@playwright/test'
import { diaperCount, ensureChild, signedIn } from './helpers'

test('a second child can be added and switched to, and each keeps its own records', async ({ browser, request, baseURL }) => {
  const firstId = await ensureChild(request, baseURL!)
  const first = await (await request.get(`/api/v1/children/${firstId}`)).json()
  const name = `Sam ${Date.now().toString(36)}`
  const { ctx, page } = await signedIn(browser)

  await page.goto('/settings')
  await page.getByRole('button', { name: 'Add another child' }).click()
  const form = page.locator('#children form')
  await form.getByLabel('Name').fill(name)
  await form.getByLabel('Born (date and time)').fill('2026-12-01T08:00')
  await form.getByRole('button', { name: 'Add' }).click()
  await expect(page.locator('#children').getByText(name)).toBeVisible()

  // Still on the first child until someone picks.
  await page.goto('/')
  await expect(page.getByRole('heading', { level: 1, name: first.name })).toBeVisible()
  const picker = page.getByRole('group', { name: 'Child' })
  await expect(picker.getByRole('button', { name: first.name })).toHaveAttribute('aria-pressed', 'true')

  await picker.getByRole('button', { name }).click()
  await expect(page.getByRole('heading', { level: 1, name })).toBeVisible()
  await page.getByRole('button', { name: 'Diaper', exact: true }).click()
  await page.getByRole('button', { name: 'Both' }).click()
  await expect(page.getByText('Wet and dirty diaper logged')).toBeVisible()

  const children = await (await request.get('/api/v1/children')).json()
  const second = children.find((c: { name: string }) => c.name === name)
  await expect.poll(() => diaperCount(request, second.id)).toBe(1)

  // The choice sticks on this device.
  await page.reload()
  await expect(page.getByRole('heading', { level: 1, name })).toBeVisible()
  await page.goto('/timeline')
  await expect(picker.getByRole('button', { name })).toHaveAttribute('aria-pressed', 'true')
  // Back to the first, so the other tests see the child they expect.
  await picker.getByRole('button', { name: first.name }).click()
  await expect(picker.getByRole('button', { name: first.name })).toHaveAttribute('aria-pressed', 'true')
  await ctx.close()
})
