// Regression tests for bugs found by the 0.23.0 QA pass.
import 'fake-indexeddb/auto'
import { expect, it } from 'vitest'
import { bottleError } from './bottle'
import { cleanDiaper } from './diapers'
import { linkHost } from './links'
import { nextText } from './meds'
import { changedSettings, type Settings } from './settings'
import { uniqueKey } from './slug'
import { dosesByAmount } from './summary'
import { ago, clock, dayKey, dayLabel } from './time'
import { earlierSteps } from './timers'
import { fullBuckets } from './trends'
import { parseNum, unlessEdited } from './units'

it('says "just now", never "just now ago"', () => {
  const now = Date.parse('2026-11-24T12:00:00Z')
  expect(ago('2026-11-24T11:59:40Z', now)).toBe('just now')
  expect(ago('2026-11-24T11:55:00Z', now)).toBe('5 min ago')
})

it('keeps the clock and weekday as written in "next dose after"', () => {
  const now = Date.parse('2026-11-24T12:00:00Z')
  const at = '2026-11-26T19:36:00Z'
  const text = nextText(at, now, 'next')
  expect(text).toContain(clock(at))
  expect(text).toBe(`next${nextText(at, now).slice('Next'.length)}`)
})

it('groups days in the household zone, not the phone’s', () => {
  // 03:00 UTC is still the evening before in Toronto.
  expect(dayKey('2026-11-25T03:00:00Z', 'America/Toronto')).toBe(dayKey('2026-11-24T20:00:00Z', 'America/Toronto'))
  expect(dayKey('2026-11-25T03:00:00Z', 'Asia/Tokyo')).not.toBe(dayKey('2026-11-24T12:00:00Z', 'Asia/Tokyo'))
  const now = new Date('2026-11-25T03:30:00Z')
  expect(dayLabel('2026-11-24T23:00:00Z', now, 'America/Toronto')).toBe('Today')
  expect(dayLabel('2026-11-24T23:00:00Z', now, 'Europe/London')).toBe('Yesterday')
})

it('averages over whole buckets only', () => {
  const day = (bucket: string, v: number) => ({ bucket, v })
  // Today (the 24th) is only partly over.
  const days = [day('2026-11-22', 8), day('2026-11-23', 10), day('2026-11-24', 1)]
  expect(fullBuckets(days, { from: '2026-11-22', bucket: 'day' }, '2026-11-24').map((b) => b.v)).toEqual([8, 10])
  // Weeks start on Monday: the one before `from` and the current one are partial.
  const weeks = [day('2026-09-28', 1), day('2026-10-05', 50), day('2026-10-12', 52), day('2026-11-23', 3)]
  expect(fullBuckets(weeks, { from: '2026-10-01', bucket: 'week' }, '2026-11-24').map((b) => b.v)).toEqual([50, 52])
  // With nothing whole yet, use what there is.
  expect(fullBuckets([day('2026-11-24', 4)], { from: '2026-11-24', bucket: 'day' }, '2026-11-24').map((b) => b.v)).toEqual([4])
})

it('makes a free key for a test type whatever its name', () => {
  expect(uniqueKey('Ferritin', [])).toBe('ferritin')
  expect(uniqueKey('Ферритин', [])).toBe('test')
  expect(uniqueKey('Ферритин', ['test'])).toBe('test_2')
  expect(uniqueKey('Bilirubin', ['bilirubin', 'bilirubin_2'])).toBe('bilirubin_3')
})

it('drops a diaper’s stool details when it’s only wet', () => {
  expect(cleanDiaper({ kind: 'wet', color: 'yellow', consistency: 'seedy', note: 'x' })).toEqual({ kind: 'wet', color: null, consistency: null, note: 'x' })
  expect(cleanDiaper({ kind: 'both', color: 'yellow', consistency: 'seedy' })).toEqual({ kind: 'both', color: 'yellow', consistency: 'seedy' })
})

it('checks a bottle the way the server does', () => {
  expect(bottleError({ breast_milk_ml: 60, formula_ml: 30 }, 10)).toBeNull()
  expect(bottleError({ breast_milk_ml: 900, formula_ml: 200 }, null)).toMatch(/1000/)
  expect(bottleError({ breast_milk_ml: -20, formula_ml: 80 }, null)).toMatch(/negative/)
  expect(bottleError({ breast_milk_ml: 0, formula_ml: 0 }, null)).toMatch(/1000/)
  expect(bottleError({ breast_milk_ml: 60, formula_ml: 0 }, 70)).toMatch(/left/)
})

it('only re-reads a rounded value the user changed', () => {
  expect(unlessEdited('9 lb 8 oz', '9 lb 8 oz', 4295, () => 4309)).toBe(4295)
  expect(unlessEdited('9 lb 9 oz', '9 lb 8 oz', 4295, () => 4337)).toBe(4337)
})

it('tells a bad number from an empty one', () => {
  expect(parseNum('')).toBeNull()
  expect(parseNum(' 2,5 ')).toBe(2.5)
  expect(parseNum('-1')).toBe(-1)
  expect(parseNum('abc')).toBeUndefined()
  expect(parseNum('1e999')).toBeUndefined()
})

it('lists each dose amount of a medicine on its own', () => {
  const d = (dose: number, given_at: string) => ({ medication: 'Acetaminophen', dose, dose_unit: 'ml', given_at })
  expect(dosesByAmount([d(1.25, 'a'), d(2.5, 'b'), d(1.25, 'c')])).toEqual([
    [
      'Acetaminophen',
      [
        ['1.25 ml', ['a', 'c']],
        ['2.5 ml', ['b']],
      ],
    ],
  ])
})

it('shows a link’s host without throwing on one the browser can’t parse', () => {
  expect(linkHost('https://clinic.example/r?id=1')).toBe('clinic.example')
  expect(linkHost('https://[x')).toBe('https://[x')
})

it('offers only "earlier" steps that stay after the start', () => {
  expect(earlierSteps('2026-11-24T12:00:00Z')).toEqual([5, 10, 15])
  expect(earlierSteps('2026-11-24T12:00:00Z', '2026-11-24T11:52:00Z')).toEqual([5])
  expect(earlierSteps('2026-11-24T12:00:00Z', '2026-11-24T11:58:00Z')).toEqual([])
})

it('saves only the household settings that changed', () => {
  const base = { time_zone: 'America/Toronto', night_start: '19:00', features: { sleep: true, baths: true }, updated_at: 'x' } as unknown as Settings
  const f = { ...base, night_start: '20:00', features: { sleep: true, baths: false } } as Settings
  expect(changedSettings(f, base)).toEqual({ night_start: '20:00', features: { sleep: true, baths: false } })
  expect(changedSettings(base, base)).toEqual({})
})
