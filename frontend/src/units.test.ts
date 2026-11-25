import { expect, it } from 'vitest'
import { fromCc, fromLbOz, fromMl, fromMm, length, temperature, toCc, toLbOz, toMl, toMm, volume, weight } from './units'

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

it('shows weights in kg, g and lb/oz', () => {
  expect(weight(3400)).toBe('3.4 kg')
  expect(weight(3456)).toBe('3.46 kg')
  expect(weight(3456, 'g')).toBe('3456 g')
  expect(weight(3400, 'lb_oz')).toBe('7 lb 8 oz')
  // 15.6 oz rounds up to the next pound, not "7 lb 16 oz".
  expect(weight(3620, 'lb_oz')).toBe('8 lb 0 oz')
  expect(fromLbOz(7, 8)).toBe(3402)
  // Every whole ounce from 1 lb to 30 lb round-trips.
  for (let oz = 16; oz <= 480; oz++) {
    const { lb, oz: o } = toLbOz(fromLbOz(Math.floor(oz / 16), oz % 16))
    expect(lb * 16 + o).toBe(oz)
  }
})

it('shows lengths in cm and inches', () => {
  expect(length(505)).toBe('50.5 cm')
  expect(length(505, 'in')).toBe('19.9 in')
  expect(toMm(50.5)).toBe(505)
  expect(toMm(19.9, 'in')).toBe(505)
  for (let t = 80; t <= 500; t++) expect(fromMm(toMm(t / 10, 'in'), 'in')).toBe(t / 10)
})
