import { expect, it } from 'vitest'
import { clockIn, inWindow } from './night'

it('matches the server rule at the edges', () => {
  for (const [t, want] of [
    ['18:59', false],
    ['19:00', true],
    ['23:59', true],
    ['00:00', true],
    ['06:59', true],
    ['07:00', false],
  ] as const)
    expect(inWindow(t, '19:00', '07:00'), t).toBe(want)
  expect(inWindow('14:00', '13:00', '15:00')).toBe(true)
  expect(inWindow('15:00', '13:00', '15:00')).toBe(false)
  expect(inWindow('12:00', '07:00', '07:00')).toBe(false)
})

it('reads the clock in the household time zone', () => {
  // 2026-11-24 01:30 UTC is 20:30 in Toronto (EST).
  expect(clockIn(new Date('2026-11-24T01:30:00Z'), 'America/Toronto')).toBe('20:30')
  expect(clockIn(new Date('2026-11-24T00:00:00Z'), 'UTC')).toBe('00:00')
})
