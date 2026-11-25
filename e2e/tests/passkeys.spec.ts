import { expect, test, type BrowserContext, type Page } from '@playwright/test'
import { signedIn } from './helpers'

/** A platform authenticator with face or fingerprint unlock, as on a phone. */
async function phone(ctx: BrowserContext, page: Page) {
  const cdp = await ctx.newCDPSession(page)
  await cdp.send('WebAuthn.enable')
  const { authenticatorId } = await cdp.send('WebAuthn.addVirtualAuthenticator', {
    options: { protocol: 'ctap2', transport: 'internal', hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true },
  })
  return { cdp, authenticatorId }
}

test('add a passkey, sign in with it on a fresh browser, then remove it', async ({ browser }) => {
  const name = `E2E key ${Date.now()}`
  const { ctx, page } = await signedIn(browser)
  const a = await phone(ctx, page)
  await page.getByRole('link', { name: 'Settings' }).click()
  const card = page.locator('#passkeys')
  await expect(card.getByRole('heading', { name: 'Passkeys' })).toBeVisible()
  await card.getByLabel('Name').fill(name)
  await card.getByRole('button', { name: 'Add a passkey' }).click()
  await expect(card.getByRole('listitem').filter({ hasText: name }).getByText('not used yet')).toBeVisible()
  const { credentials } = await a.cdp.send('WebAuthn.getCredentials', { authenticatorId: a.authenticatorId })
  const cred = credentials.at(-1)!
  expect(cred.isResidentCredential).toBe(true)

  // The passkey syncs to another device: a fresh browser, not signed in.
  const ctx2 = await browser.newContext({ storageState: { cookies: [], origins: [] } })
  const page2 = await ctx2.newPage()
  const b = await phone(ctx2, page2)
  await b.cdp.send('WebAuthn.addCredential', { authenticatorId: b.authenticatorId, credential: cred })
  await page2.goto('/')
  await expect(page2).toHaveURL(/\/login$/)
  await page2.getByRole('button', { name: 'Sign in with a passkey' }).click()
  await expect(page2.getByRole('region', { name: 'Status' })).toBeVisible()
  await ctx2.close()

  await page.reload()
  const row = card.getByRole('listitem').filter({ hasText: name })
  await expect(row.getByText(/last used/)).toBeVisible()
  await row.getByRole('button', { name: `Remove passkey ${name}` }).click()
  await expect(row).toHaveCount(0)

  // Removed: it no longer signs in, and the page says so.
  const ctx3 = await browser.newContext({ storageState: { cookies: [], origins: [] } })
  const page3 = await ctx3.newPage()
  const c = await phone(ctx3, page3)
  await c.cdp.send('WebAuthn.addCredential', { authenticatorId: c.authenticatorId, credential: cred })
  await page3.goto('/login')
  await page3.getByRole('button', { name: 'Sign in with a passkey' }).click()
  await expect(page3.getByRole('alert')).toHaveText(/That passkey wasn’t accepted/)
  await ctx3.close()
  await ctx.close()
})

test('cancelling the passkey prompt leaves the password form working', async ({ browser }) => {
  const ctx = await browser.newContext({ storageState: { cookies: [], origins: [] } })
  const page = await ctx.newPage()
  const cdp = await ctx.newCDPSession(page)
  await cdp.send('WebAuthn.enable')
  // An authenticator with no passkeys on it: the browser reports NotAllowedError.
  await cdp.send('WebAuthn.addVirtualAuthenticator', {
    options: { protocol: 'ctap2', transport: 'internal', hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true },
  })
  await page.goto('/login')
  await page.getByRole('button', { name: 'Sign in with a passkey' }).click()
  await expect(page.getByRole('alert')).toHaveText(/Cancelled, or the passkey wasn’t available/)
  await expect(page.getByLabel('Username')).toBeEditable()
  await ctx.close()
})
