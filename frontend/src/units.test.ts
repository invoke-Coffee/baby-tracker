import { expect, it } from 'vitest'
import { fromMl, toMl, volume } from './units'

it('converts volumes both ways', () => {
  expect(volume(90)).toBe('90 ml')
  expect(volume(90, 'oz')).toBe('3 oz')
  expect(toMl(3, 'oz')).toBe(89)
  expect(fromMl(toMl(4, 'oz'), 'oz')).toBe(4)
  expect(toMl(120)).toBe(120)
})
