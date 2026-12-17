// Admins managing the household's people, and editing a child.
import { expect, request as pwRequest, test, type APIRequestContext } from '@playwright/test'
import { ensureChild, origin, signedIn } from './helpers'

const PW = 'a long first password'

/** A new person, and a request context signed in as them. */
async function person(request: APIRequestContext, baseURL: string) {
  const username = `p${Date.now().toString(36)}`
  const res = await request.post('/api/v1/users', { headers: origin(baseURL), data: { username, display_name: `Pat ${username}`, password: PW } })
  expect(res.status()).toBe(201)
  return { username, name: `Pat ${username}`, id: (await res.json()).id as string }
}

async function signIn(baseURL: string, username: string, password: string) {
  const ctx = await pwRequest.newContext({ baseURL })
  const res = await ctx.post('/api/v1/auth/login', { headers: origin(baseURL), data: { username, password } })
  return { ctx, status: res.status() }
}

test('an admin renames someone, makes them admin and resets their password', async ({ browser, request, baseURL }) => {
  const p = await person(request, baseURL!)
  const { ctx, page } = await signedIn(browser)
  await page.goto('/settings')
  await page.getByRole('button', { name: `Edit ${p.name}` }).click()
  const sheet = page.getByRole('dialog', { name: p.name })
  await sheet.getByLabel('Name').fill(`${p.name} R`)
  await sheet.getByLabel('Admin (can add people and change settings)').check()
  await sheet.getByLabel('New password').fill('a brand new password')
  await sheet.getByRole('button', { name: 'Save' }).click()
  await expect(sheet).toBeHidden()
  const row = page.locator('li', { hasText: `${p.name} R` })
  await expect(row.getByText('Admin', { exact: true })).toBeVisible()
  // The new password first: a failed attempt slows the next one down.
  expect((await signIn(baseURL!, p.username, 'a brand new password')).status).toBe(200)
  expect((await signIn(baseURL!, p.username, PW)).status).toBe(401)
  await ctx.close()
})

test('an admin signs someone out and disables, then enables, them', async ({ browser, request, baseURL }) => {
  const p = await person(request, baseURL!)
  const theirs = await signIn(baseURL!, p.username, PW)
  expect(theirs.status).toBe(200)
  const { ctx, page } = await signedIn(browser)
  await page.goto('/settings')
  await page.getByRole('button', { name: `Edit ${p.name}` }).click()
  const sheet = page.getByRole('dialog', { name: p.name })
  await sheet.getByRole('button', { name: 'Sign out' }).first().click()
  await expect(sheet.getByText('Not signed in anywhere.')).toBeVisible()
  expect((await theirs.ctx.get('/api/v1/auth/me')).status()).toBe(401)

  page.once('dialog', (d) => d.accept())
  await sheet.getByRole('button', { name: 'Disable' }).click()
  await expect(sheet).toBeHidden()
  await expect(page.locator('li', { hasText: p.name }).getByText('Disabled', { exact: true })).toBeVisible()
  expect((await signIn(baseURL!, p.username, PW)).status).toBe(401)

  await page.getByRole('button', { name: `Edit ${p.name}` }).click()
  await sheet.getByRole('button', { name: 'Enable' }).click()
  await expect(sheet).toBeHidden()
  await expect(page.locator('li', { hasText: p.name }).getByText('Disabled', { exact: true })).toHaveCount(0)
  await ctx.close()
})

test('a child can be edited', async ({ browser, request, baseURL }) => {
  const id = await ensureChild(request, baseURL!)
  const before = await (await request.get(`/api/v1/children/${id}`)).json()
  const { ctx, page } = await signedIn(browser)
  await page.goto('/settings')
  await page.getByRole('button', { name: `Edit ${before.name}` }).click()
  const sheet = page.getByRole('dialog', { name: `Edit ${before.name}` })
  await sheet.getByLabel('Name').fill(`${before.name} Q`)
  await sheet.getByRole('button', { name: 'Save' }).click()
  await expect(sheet).toBeHidden()
  await expect(page.locator('#children').getByText(`${before.name} Q`)).toBeVisible()
  // Put it back for the other tests.
  const now = await (await request.get(`/api/v1/children/${id}`)).json()
  expect(now.born_at).toBe(before.born_at)
  await request.patch(`/api/v1/children/${id}`, { headers: origin(baseURL!), data: { name: before.name } })
  await ctx.close()
})
