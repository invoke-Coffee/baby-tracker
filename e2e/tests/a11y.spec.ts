import AxeBuilder from '@axe-core/playwright'
import { expect, test, type Page } from '@playwright/test'
import { ensureChild, signedIn, stopTimers } from './helpers'

async function axe(page: Page, what: string) {
  const r = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa']).analyze()
  const found = r.violations.map((v) => `${v.id} (${v.impact}): ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)
  expect(found, what).toEqual([])
}

test.beforeEach(async ({ request, baseURL }) => {
  await stopTimers(request, baseURL!, await ensureChild(request, baseURL!))
})

// Sage follows the phone's light or dark setting; the night palette (Moss) overrides both.
for (const palette of ['light', 'dark', 'night'] as const) {
  const night = palette === 'night'
  test(`every screen and sheet passes axe (${palette} palette)`, async ({ browser }) => {
    const { ctx, page } = await signedIn(browser)
    await page.emulateMedia({ colorScheme: palette === 'light' ? 'light' : 'dark' })
    // Pin the palette: left on auto, the night window would decide by the clock.
    await page.evaluate((v) => localStorage.setItem('night-palette', v), night ? 'on' : 'off')
    await page.reload()
    await expect(page.locator('html[data-night]')).toHaveCount(night ? 1 : 0)
    await expect(page.getByRole('button', { name: 'Feed' })).toBeVisible()
    await axe(page, 'home')

    const sheet = async (button: string, what: string, more?: () => Promise<void>) => {
      await page.getByRole('button', { name: button, exact: true }).click()
      await expect(page.locator('dialog[open]')).toBeVisible()
      await more?.()
      await axe(page, what)
      await page.keyboard.press('Escape')
      await expect(page.locator('dialog[open]')).toHaveCount(0)
    }
    await sheet('Diaper', 'diaper sheet', () => page.getByRole('button', { name: /Add details/ }).click())
    await sheet('Feed', 'feed sheet')
    await sheet('Feed', 'bottle', () => page.getByRole('tab', { name: 'Bottle' }).click())
    await sheet('Feed', 'past feed', async () => {
      await page.getByRole('tab', { name: 'Breast' }).click()
      await page.getByRole('button', { name: 'Log a past feed' }).click()
    })
    await sheet('Pump', 'pump sheet')
    await sheet('Meds & temperature', 'meds sheet')
    await sheet('Meds & temperature', 'temperature', () => page.getByRole('button', { name: 'Log a temperature' }).click())

    // With timers running: the banner and its controls.
    await page.getByRole('button', { name: 'Sleep', exact: true }).click()
    await page.getByRole('button', { name: 'Feed', exact: true }).click()
    await page.getByRole('tab', { name: 'Breast' }).click()
    await page.getByRole('button', { name: /^Left/ }).click()
    await expect(page.getByRole('region', { name: 'Running timers' }).getByText('Feeding · Left')).toBeVisible()
    await axe(page, 'home with timers')

    await page.getByRole('link', { name: 'Timeline' }).click()
    await expect(page.locator('.entry').first()).toBeVisible()
    await axe(page, 'timeline')
    await page.locator('.entry:not([disabled])').first().click()
    await expect(page.locator('dialog[open]')).toBeVisible()
    await axe(page, 'edit sheet')
    await page.keyboard.press('Escape')

    await page.getByRole('link', { name: 'Trends' }).click()
    const stashOn = (await (await page.request.get('/api/v1/settings')).json()).features.milk_stash
    await expect(page.locator('.chart .recharts-wrapper')).toHaveCount(stashOn ? 8 : 7)
    await axe(page, 'trends')

    await page.getByRole('link', { name: 'Health' }).click()
    await expect(page.locator('.chart .recharts-wrapper')).toHaveCount(4)
    await axe(page, 'health')
    await page.getByRole('button', { name: 'Add measurements' }).click()
    await expect(page.locator('dialog[open]')).toBeVisible()
    await axe(page, 'measurements sheet')
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'Add result' }).click()
    await page.locator('dialog[open]').getByLabel('Test').selectOption({ label: 'Pulse oximetry (heart screen)' })
    await axe(page, 'test result sheet')
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'Add visit' }).click()
    await expect(page.locator('dialog[open]')).toBeVisible()
    await axe(page, 'visit sheet')
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'Add document' }).click()
    await expect(page.locator('dialog[open]')).toBeVisible()
    await axe(page, 'document sheet')
    await page.keyboard.press('Escape')

    await page.getByRole('link', { name: /Visit summary/ }).click()
    await expect(page.getByRole('heading', { name: /the last 48 hours/ })).toBeVisible()
    await axe(page, 'visit summary')
    await page.goto('/stash')
    await expect(page.getByRole('heading', { name: 'Milk stash' })).toBeVisible()
    await axe(page, 'milk stash')
    await page.request.patch('/api/v1/settings', { headers: { Origin: new URL(page.url()).origin }, data: { features: { milk_stash: true, medications: true, milestones: true } } })
    await page.goto('/health/milestones')
    await expect(page.locator('details[open]').first()).toBeVisible()
    await axe(page, 'milestones')
    await page.getByRole('link', { name: 'Settings' }).click()
    await expect(page.getByRole('heading', { name: 'Household settings' })).toBeVisible()
    await axe(page, 'settings')
    await ctx.close()
  })
}

test('the sign-in page passes axe', async ({ browser }) => {
  const ctx = await browser.newContext({ storageState: { cookies: [], origins: [] } })
  const page = await ctx.newPage()
  await page.goto('/login')
  await expect(page.getByRole('button', { name: 'Sign in', exact: true })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Sign in with a passkey' })).toBeVisible()
  await axe(page, 'sign-in')
  await ctx.close()
})

test('the back gesture closes a sheet and stays on the page', async ({ browser }) => {
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('link', { name: 'Timeline' }).click()
  await page.getByRole('link', { name: 'Home' }).click()
  await page.getByRole('button', { name: 'Feed', exact: true }).click()
  await expect(page.locator('dialog[open]')).toBeVisible()
  await page.goBack()
  await expect(page.locator('dialog[open]')).toHaveCount(0)
  await expect(page).toHaveURL(/\/$/)
  // Closing with ✕ doesn't leave an extra history entry behind.
  await page.getByRole('button', { name: 'Feed', exact: true }).click()
  await page.getByRole('button', { name: 'Close' }).click()
  await page.waitForTimeout(100)
  await page.goBack()
  await expect(page).toHaveURL(/\/timeline$/)
  await ctx.close()
})

test('opening a sheet responds within the INP budget (200 ms)', async ({ browser }) => {
  const { ctx, page } = await signedIn(browser)
  await page.evaluate(() => {
    const w = window as unknown as { worst: number }
    w.worst = 0
    new PerformanceObserver((list) => {
      for (const e of list.getEntries()) w.worst = Math.max(w.worst, e.duration)
    }).observe({ type: 'event', durationThreshold: 16, buffered: true } as PerformanceObserverInit)
  })
  for (const b of ['Feed', 'Diaper', 'Pump']) {
    await page.getByRole('button', { name: b, exact: true }).click()
    await expect(page.locator('dialog[open]')).toBeVisible()
    await page.keyboard.press('Escape')
  }
  await page.waitForTimeout(300)
  const worst = await page.evaluate(() => (window as unknown as { worst: number }).worst)
  expect(worst).toBeLessThan(200)
  await ctx.close()
})
