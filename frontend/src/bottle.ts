import { volume, type VolumeUnit } from './units'

export type Milk = 'breast_milk' | 'formula' | 'mixed'

/** What the bottle form holds: one amount of one milk, or an amount of each. */
export type BottleMilk = {
  milk: Milk
  amount: number | null
  breast: number | null
  formula: number | null
}

export function bottleMilk(f: { milk_type?: Milk | null; amount_ml?: number | null; breast_milk_ml?: number | null; formula_ml?: number | null }): BottleMilk {
  return {
    milk: f.milk_type ?? 'breast_milk',
    amount: f.amount_ml ?? null,
    breast: f.breast_milk_ml ?? null,
    formula: f.formula_ml ?? null,
  }
}

/** Breast milk and formula prepared, or null while nothing is filled in. */
export function bottleParts(v: BottleMilk): { breast_milk_ml: number; formula_ml: number } | null {
  const [b, f] = v.milk === 'mixed' ? [v.breast ?? 0, v.formula ?? 0] : v.milk === 'formula' ? [0, v.amount ?? 0] : [v.amount ?? 0, 0]
  return b + f > 0 ? { breast_milk_ml: b, formula_ml: f } : null
}

/** A bottle's total from a request body: the parts, or an older client's `amount_ml`. */
export function bottleTotal(b: Record<string, unknown>): number {
  return b.amount_ml != null ? Number(b.amount_ml) : Number(b.breast_milk_ml ?? 0) + Number(b.formula_ml ?? 0)
}

/** "90 ml formula", or "60 ml breast milk + 30 ml formula". */
export function milkText(breast: number, formula: number, unit: VolumeUnit): string {
  if (!formula) return `${volume(breast, unit)} breast milk`
  if (!breast) return `${volume(formula, unit)} formula`
  return `${volume(breast, unit)} breast milk + ${volume(formula, unit)} formula`
}
