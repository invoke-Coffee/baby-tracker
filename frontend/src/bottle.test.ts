import { expect, it } from 'vitest'
import { bottleMilk, bottleParts, bottleTotal, milkText } from './bottle'

it('turns the form into breast milk and formula', () => {
  expect(bottleParts({ milk: 'breast_milk', amount: 90, breast: 10, formula: 10 })).toEqual({ breast_milk_ml: 90, formula_ml: 0 })
  expect(bottleParts({ milk: 'formula', amount: 90, breast: null, formula: null })).toEqual({ breast_milk_ml: 0, formula_ml: 90 })
  expect(bottleParts({ milk: 'mixed', amount: 90, breast: 60, formula: null })).toEqual({ breast_milk_ml: 60, formula_ml: 0 })
  expect(bottleParts({ milk: 'mixed', amount: null, breast: null, formula: null })).toBeNull()
  expect(
    bottleMilk({
      milk_type: 'mixed',
      amount_ml: 90,
      breast_milk_ml: 60,
      formula_ml: 30,
    }),
  ).toEqual({ milk: 'mixed', amount: 90, breast: 60, formula: 30 })
})

it('describes the milk and totals queued bottles', () => {
  expect(milkText(90, 0, 'ml')).toBe('90 ml breast milk')
  expect(milkText(0, 90, 'ml')).toBe('90 ml formula')
  expect(milkText(60, 30, 'ml')).toBe('60 ml breast milk + 30 ml formula')
  expect(bottleTotal({ breast_milk_ml: 60, formula_ml: 30 })).toBe(90)
  expect(bottleTotal({ amount_ml: 120, milk_type: 'formula' })).toBe(120)
})
