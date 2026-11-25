import { expect, test, type Page } from '@playwright/test'
import { signedIn } from './helpers'

// The provider protocol is tested in the backend (tests/oidc.rs, a mock
// provider). Here: what the screens do when OIDC is configured, by mocking
// /auth/methods (the local stack has no provider).
const SIGNED_OUT = { storageState: { cookies: [], origins: [] } }

async function withOidc(page: Page, password = true) {
  await page.route('**/api/v1/auth/methods', (r) => r.fulfill({ json: { password, passkeys: true, oidc: 'Home ID' } }))
}

test('the sign-in button goes to the provider start', async ({ browser }) => {
  const ctx = await browser.newContext(SIGNED_OUT)
  const page = await ctx.newPage()
  await withOidc(page)
  await page.goto('/login')
  const button = page.getByRole('link', { name: 'Sign in with Home ID' })
  await expect(button).toHaveAttribute('href', '/api/v1/auth/oidc/start')
  await expect(page.getByLabel('Password')).toBeVisible()
  await ctx.close()
})

test('a refused sign-in is explained', async ({ browser }) => {
  const ctx = await browser.newContext(SIGNED_OUT)
  const page = await ctx.newPage()
  await withOidc(page)
  await page.goto('/login?oidc_error=unknown')
  await expect(page.getByRole('alert')).toContainText('isn’t linked to anyone here')
  await ctx.close()
})

test('with passwords off, the admin can still reach the password form', async ({ browser }) => {
  const ctx = await browser.newContext(SIGNED_OUT)
  const page = await ctx.newPage()
  await withOidc(page, false)
  await page.goto('/login')
  await expect(page.getByLabel('Password')).toHaveCount(0)
  await page.getByRole('button', { name: 'Use a password (administrator)' }).click()
  await expect(page.getByLabel('Password')).toBeVisible()
  await ctx.close()
})

test('settings offers linking, and is hidden without a provider', async ({ browser }) => {
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('link', { name: 'Settings' }).click()
  await expect(page.getByRole('heading', { name: 'Passkeys' })).toBeVisible()
  await expect(page.locator('#sign-in-with')).toHaveCount(0)

  await withOidc(page)
  await page.route('**/api/v1/auth/oidc/identities', (r) => r.fulfill({ json: [] }))
  await page.goto('/settings?oidc=linked')
  const card = page.locator('#sign-in-with')
  await expect(card.getByRole('heading', { name: 'Sign in with Home ID' })).toBeVisible()
  await expect(card.getByRole('status')).toHaveText('Linked.')
  // Not configured on this server, so starting a link says so.
  await card.getByRole('button', { name: 'Link your Home ID account' }).click()
  await expect(card.getByRole('alert')).toBeVisible()
  await ctx.close()
})
