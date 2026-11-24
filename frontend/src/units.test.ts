import { expect, it } from 'vitest'
import { fromCc, fromMl, temperature, toCc, toMl, volume } from './units'

it('converts volumes both ways', () => {
  expect(volume(90)).toBe('90 ml')
  expect(volume(90, 'oz')).toBe('3 oz')
  expect(toMl(3, 'oz')).toBe(89)
  expect(fromMl(toMl(4, 'oz'), 'oz')).toBe(4)
  expect(toMl(120)).toBe(120)
})

it('round-trips every tenth of a degree in both units', () => {
  for (const unit of ['c', 'f'] as const) {
    const [lo, hi] = unit === 'c' ? [300, 450] : [860, 1130]
    for (let t = lo; t <= hi; t++) {
      const v = t / 10
      expect(fromCc(toCc(v, unit), unit), `${v} °${unit}`).toBe(v)
    }
  }
  expect(toCc(37.5)).toBe(3750)
  expect(toCc(98.6, 'f')).toBe(3700)
  expect(temperature(3714, 'f')).toBe('98.9 °F')
  expect(temperature(3800)).toBe('38.0 °C')
})
