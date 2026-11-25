import { expect, test } from '@playwright/test'
import { ensureChild, origin, signedIn } from './helpers'

test.beforeEach(async ({ request, baseURL }) => {
  await ensureChild(request, baseURL!)
  const res = await request.patch('/api/v1/settings', { headers: origin(baseURL!), data: { features: { milk_stash: true, medications: true, milestones: true } } })
  expect(res.status()).toBe(200)
})

test('mark a milestone, add a note, then remove the mark', async ({ browser }) => {
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('link', { name: 'Health' }).click()
  await page.getByRole('link', { name: /^Milestones/ }).click()
  await expect(page.getByRole('heading', { name: 'Milestones' })).toBeVisible()
  await expect(page.getByText(/ is .* old/)).toBeVisible()

  const section = page.locator('details[open]').first()
  await expect(section.locator('summary')).toHaveText(/^(Due by|Coming up)/)
  const box = section.getByRole('checkbox').first()
  const text = (await box.locator('xpath=following-sibling::span').textContent())!
  // The box follows the server's state (updated at once, then confirmed), so click and wait.
  if (await box.isChecked()) {
    await box.click()
    await expect(box).not.toBeChecked()
  }
  await box.click()
  await expect(box).toBeChecked()
  const when = section.getByRole('button', { name: `Change the date or note: ${text}` })
  await expect(when).toBeVisible()
  await expect(section.locator('summary')).toContainText(/[1-9]\d* of \d+ marked/)

  await when.click()
  const sheet = page.locator('dialog[open]')
  await sheet.getByLabel('Note').fill('At grandma’s')
  await sheet.getByRole('button', { name: 'Save' }).click()
  await expect(sheet).toHaveCount(0)
  await expect(when).toHaveText(/· note$/)

  // Marks reach other devices: a second browser sees it.
  const other = await signedIn(browser)
  await other.page.goto('/health/milestones')
  await expect(other.page.getByRole('checkbox', { name: text, exact: true })).toBeChecked()
  await other.ctx.close()

  await box.click()
  await expect(box).not.toBeChecked()
  await expect(when).toHaveCount(0)
  await ctx.close()
})
