import { expect, it } from 'vitest'
import { dayLabel, since, toLocalInput, fromLocalInput } from './time'

it('says how long ago', () => {
  const now = Date.parse('2026-11-24T12:00:00Z')
  expect(since('2026-11-24T11:59:40Z', now)).toBe('just now')
  expect(since('2026-11-24T11:55:00Z', now)).toBe('5 min')
  expect(since('2026-11-24T10:40:00Z', now)).toBe('1 h 20 min')
  expect(since('2026-11-24T10:00:00Z', now)).toBe('2 h')
  expect(since('2026-11-22T09:00:00Z', now)).toBe('2 d 3 h')
})

it('labels days', () => {
  const now = new Date('2026-11-24T12:00:00')
  expect(dayLabel(new Date('2026-11-24T01:00:00').toISOString(), now)).toBe('Today')
  expect(dayLabel(new Date('2026-11-23T23:00:00').toISOString(), now)).toBe('Yesterday')
})

it('round-trips datetime-local values', () => {
  const iso = new Date('2026-11-24T03:12:00').toISOString()
  expect(fromLocalInput(toLocalInput(iso))).toBe(iso)
})
