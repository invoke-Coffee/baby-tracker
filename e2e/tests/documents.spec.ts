import { expect, test } from '@playwright/test'
import { ensureChild, signedIn } from './helpers'

test.beforeEach(async ({ request, baseURL }) => {
  await ensureChild(request, baseURL!)
})

const has = (b: Buffer, s: string) => b.includes(Buffer.from(s))

test('a photo and an iPhone HEIC upload without their location; a link opens safely', async ({ browser, request }) => {
  const stamp = Date.now()
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('link', { name: 'Health' }).click()
  const card = page.locator('section.card').filter({ has: page.getByRole('heading', { name: 'Documents' }) })

  for (const [file, title] of [
    ['fixtures/gps.jpg', `Rash ${stamp}`],
    ['fixtures/iphone.heic', `Bloodwork ${stamp}`],
  ]) {
    await card.getByRole('button', { name: 'Add document' }).click()
    const sheet = page.locator('dialog[open]')
    await sheet.getByLabel('Photo or PDF', { exact: true }).setInputFiles(file)
    await sheet.getByLabel('Title (optional)').fill(title)
    await sheet.getByRole('button', { name: 'Save' }).click()
    await expect(page.getByText(`${title} saved`)).toBeVisible()
    const row = card.getByRole('listitem').filter({ hasText: title })
    await expect(row).toBeVisible()
    // The thumbnail is the re-encoded JPEG, and it has no EXIF.
    const img = row.locator('img')
    await expect.poll(() => img.evaluate((i: HTMLImageElement) => i.complete && i.naturalWidth)).toBeGreaterThan(0)
    const res = await request.get((await img.getAttribute('src'))!)
    expect(res.headers()['content-type']).toBe('image/jpeg')
    expect(res.headers()['content-security-policy']).toMatch(/^sandbox/)
    const body = await res.body()
    expect(has(body, 'Exif') || has(body, 'iPhone')).toBe(false)
  }

  // A link: opens in a new tab with no opener and no referrer.
  await card.getByRole('button', { name: 'Add document' }).click()
  const sheet = page.locator('dialog[open]')
  await sheet.getByText('Link', { exact: true }).click()
  await sheet.getByLabel('Web address').fill('https://portal.example.org/results')
  await sheet.getByLabel('Title').fill(`Portal ${stamp}`)
  await sheet.getByRole('button', { name: 'Save' }).click()
  const link = card.getByRole('link', { name: new RegExp(`Portal ${stamp}`) })
  await expect(link).toHaveAttribute('rel', 'noopener noreferrer')
  await expect(link).toHaveAttribute('href', 'https://portal.example.org/results')
  await ctx.close()
})

test('a PDF with HTML inside is refused, with the reason', async ({ browser }) => {
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('link', { name: 'Health' }).click()
  await page.getByRole('button', { name: 'Add document' }).click()
  const sheet = page.locator('dialog[open]')
  await sheet.getByLabel('Photo or PDF', { exact: true }).setInputFiles({
    name: 'results.pdf',
    mimeType: 'application/pdf',
    buffer: Buffer.from('%PDF-1.4\n<html><body><script>alert(document.cookie)</script></body></html>\n%%EOF\n'),
  })
  await sheet.getByRole('button', { name: 'Save' }).click()
  await expect(sheet.getByText(/contains HTML/)).toBeVisible()
  await ctx.close()
})

test('a document added from a visit belongs to it', async ({ browser, request }) => {
  const { ctx, page } = await signedIn(browser)
  await page.getByRole('link', { name: 'Health' }).click()
  await page.getByRole('button', { name: 'Add visit' }).click()
  await page.locator('dialog[open]').getByLabel('Reason').fill(`Two-week check ${Date.now()}`)
  await page.locator('dialog[open]').getByRole('button', { name: 'Save visit' }).click()
  const docs = page.locator('section.card').filter({ has: page.getByRole('heading', { name: 'Documents' }) })
  await docs.getByRole('button', { name: 'Add' }).click()
  const sheet = page.locator('dialog[open]')
  await sheet.getByLabel('Photo or PDF', { exact: true }).setInputFiles({
    name: 'Discharge summary.pdf',
    mimeType: 'application/pdf',
    buffer: Buffer.from('%PDF-1.4\n1 0 obj << /Type /Catalog >> endobj\ntrailer << /Root 1 0 R >>\n%%EOF\n'),
  })
  await sheet.getByRole('button', { name: 'Save' }).click()
  const row = docs.getByRole('link', { name: /Discharge summary/ })
  await expect(row).toHaveAttribute('download', '')
  const hub = await (await request.get(`/api/v1/appointments/${page.url().split('/').pop()}`)).json()
  expect(hub.documents.map((d: { title: string; kind: string }) => [d.title, d.kind])).toEqual([['Discharge summary', 'pdf']])
  await ctx.close()
})
