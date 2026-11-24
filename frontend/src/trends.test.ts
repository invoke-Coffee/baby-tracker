import { expect, it } from 'vitest'
import { addDays, axisHours, daysBetween, hm, localDate, rangeQuery } from './trends'

it('does calendar arithmetic without time zones', () => {
  expect(addDays('2026-11-01', -6)).toBe('2026-10-26')
  expect(addDays('2026-03-01', -1)).toBe('2026-02-28')
  expect(daysBetween('2026-10-29', '2026-11-04')).toBe(6)
  expect(localDate(new Date('2026-11-24T03:00:00Z'), 'America/Toronto')).toBe('2026-11-23')
})

it('picks ranges and buckets', () => {
  expect(rangeQuery('7d', '2026-11-24', '2026-11-01')).toEqual({ from: '2026-11-18', to: '2026-11-24', bucket: 'day' })
  expect(rangeQuery('30d', '2026-11-24', '2026-11-20')).toEqual({ from: '2026-11-20', to: '2026-11-24', bucket: 'day' })
  expect(rangeQuery('all', '2027-06-01', '2026-11-01').bucket).toBe('week')
  expect(rangeQuery('all', '2029-06-01', '2026-11-01').from).toBe('2027-06-02') // 730 days back; 2028 is a leap year
})

it('formats durations', () => {
  expect(hm(45)).toBe('45 min')
  expect(hm(800)).toBe('13 h 20 min')
  expect(hm(120)).toBe('2 h')
})

it('labels hour axes briefly', () => {
  expect(axisHours(0.45)).toBe('27m')
  expect(axisHours(2)).toBe('2h')
  expect(axisHours(1.5)).toBe('1h30')
})
