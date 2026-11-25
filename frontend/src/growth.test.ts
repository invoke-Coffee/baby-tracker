import { expect, it } from 'vitest'
import { ageLabel, ageTicks, ageWindow, chartUnit, ordinal, percentileText } from './growth'

it('writes percentiles plainly', () => {
  expect([1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 50, 97].map(ordinal)).toEqual(['1st', '2nd', '3rd', '4th', '11th', '12th', '13th', '21st', '22nd', '23rd', '50th', '97th'])
  expect(percentileText(37.6)).toBe('38th percentile')
  expect(percentileText(0.4)).toBe('below the 1st percentile')
  expect(percentileText(99.6)).toBe('above the 99th percentile')
  expect(percentileText(null)).toBe('outside the WHO tables for this age')
})

it('labels ages in weeks, then months', () => {
  expect(ageLabel(28, 100)).toBe('4 wk')
  expect(ageLabel(183, 300)).toBe('6 mo')
  expect(ageTicks(0, 63)).toEqual([0, 7, 14, 21, 28, 35, 42, 49, 56, 63])
  expect(ageTicks(0, 365).slice(0, 3)).toEqual([0, 30, 61])
  expect(ageTicks(10, 40)).toEqual([14, 21, 28, 35])
})

it('fits the chart to the measurements', () => {
  expect(ageWindow([], 183)).toEqual([0, 183])
  // One reading: a week either side.
  expect(ageWindow([30], 183)).toEqual([23, 37])
  // Birth to two months: a week before birth is cut at 0.
  expect(ageWindow([0, 14, 60], 183)).toEqual([0, 67])
  // A year of readings: a tenth of the span either side, within the curves.
  expect(ageWindow([100, 465], 500)).toEqual([63, 500])
})

it('draws weight in kg or lb, length in cm or in', () => {
  expect(chartUnit('weight_g', 'g', 'cm').from(3400)).toBe(3.4)
  expect(chartUnit('weight_g', 'lb_oz', 'cm').unit).toBe('lb')
  expect(chartUnit('head_mm', 'kg', 'in').from(254)).toBe(10)
})
