import { expect, it } from 'vitest'
import { bottleMilk, bottleParts, bottleStart, bottleTotal, lastUsed, milkText, partsOf } from './bottle'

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

it('starts the feed sheet where this child left off', () => {
  const server = {
    last_feed: { kind: 'breast', started_at: '2026-11-25T10:00:00Z' },
    last_bottle: { kind: 'bottle', started_at: '2026-11-25T07:00:00Z', breast_milk_ml: 60, formula_ml: 30 },
  }
  expect(lastUsed('kid', server, [])).toEqual({ kind: 'breast', bottle: { breast_milk_ml: 60, formula_ml: 30 } })
  // A bottle still queued offline is newer than both.
  const queued = [
    { path: '/api/v1/feeds', body: { child_id: 'kid', kind: 'bottle', started_at: '2026-11-25T11:00:00Z', breast_milk_ml: 0, formula_ml: 120 } },
    { path: '/api/v1/feeds', body: { child_id: 'other', kind: 'bottle', started_at: '2026-11-25T12:00:00Z', breast_milk_ml: 50, formula_ml: 0 } },
  ]
  expect(lastUsed('kid', server, queued)).toEqual({ kind: 'bottle', bottle: { breast_milk_ml: 0, formula_ml: 120 } })
  expect(lastUsed('kid', undefined, [])).toEqual({ kind: null, bottle: null })
  expect(partsOf({ amount_ml: 90, milk_type: 'formula' })).toEqual({ breast_milk_ml: 0, formula_ml: 90 })

  expect(bottleStart({ breast_milk_ml: 60, formula_ml: 30 }, [120])).toEqual({ milk: 'mixed', amount: 90, breast: 60, formula: 30 })
  expect(bottleStart({ breast_milk_ml: 0, formula_ml: 90 }, [120])).toEqual({ milk: 'formula', amount: 90, breast: null, formula: null })
  expect(bottleStart(null, [120])).toEqual({ milk: 'breast_milk', amount: 120, breast: null, formula: null })
})
