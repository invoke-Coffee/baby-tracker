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

type Parts = { breast_milk_ml: number; formula_ml: number }
type Body = Record<string, unknown>

/** A bottle's parts from a record or a request body (either form). */
export function partsOf(b: Body): Parts {
  if (b.breast_milk_ml != null || b.formula_ml != null) return { breast_milk_ml: Number(b.breast_milk_ml ?? 0), formula_ml: Number(b.formula_ml ?? 0) }
  const a = Number(b.amount_ml ?? 0)
  return b.milk_type === 'formula' ? { breast_milk_ml: 0, formula_ml: a } : { breast_milk_ml: a, formula_ml: 0 }
}

/** The bottle form's starting point: the last bottle's milk and amounts, else the most used amount. */
export function bottleStart(last: Parts | null | undefined, presets: number[]): BottleMilk {
  if (!last) return { milk: 'breast_milk', amount: presets[0] ?? null, breast: null, formula: null }
  const { breast_milk_ml: b, formula_ml: f } = last
  if (b && f) return { milk: 'mixed', amount: b + f, breast: b, formula: f }
  return { milk: f ? 'formula' : 'breast_milk', amount: b + f, breast: null, formula: null }
}

type Fed = { kind: string; started_at: string }

/**
 * What this child was last fed, for the feed sheet's defaults: the kind of
 * the latest feed and the latest bottle, counting feeds still queued offline.
 */
export function lastUsed(
  childId: string,
  server: { last_feed?: Fed | null; last_bottle?: (Fed & Body) | null } | undefined,
  queued: readonly { path: string; body: Body }[],
): { kind: 'breast' | 'bottle' | null; bottle: Parts | null } {
  const mine = queued
    .filter((q) => q.body.child_id === childId && (q.path === '/api/v1/feeds' || q.path === '/api/v1/feeds/start'))
    .map((q) => ({ kind: q.path === '/api/v1/feeds/start' ? 'breast' : String(q.body.kind), started_at: String(q.body.started_at ?? ''), body: q.body }))
  const newest = <T extends Fed>(xs: (T | null | undefined)[]) => xs.filter((x): x is T => !!x).sort((a, b) => b.started_at.localeCompare(a.started_at))[0]
  const feed = newest<Fed>([server?.last_feed, ...mine])
  const bottle = newest<Fed & { body?: Body }>([server?.last_bottle && { ...server.last_bottle, body: server.last_bottle }, ...mine.filter((m) => m.kind === 'bottle')])
  return {
    kind: feed ? (feed.kind === 'bottle' ? 'bottle' : 'breast') : null,
    bottle: bottle?.body ? partsOf(bottle.body) : null,
  }
}

/** What the server would refuse about a bottle, in words, or null. */
export function bottleError(p: { breast_milk_ml: number; formula_ml: number }, leftover: number | null | undefined): string | null {
  if (p.breast_milk_ml < 0 || p.formula_ml < 0) return 'Amounts can’t be negative.'
  const total = p.breast_milk_ml + p.formula_ml
  if (!(total >= 1 && total <= 1000)) return 'A bottle holds between 1 and 1000 ml.'
  if (leftover != null && (leftover < 0 || leftover > total)) return 'What’s left can’t be more than the bottle.'
  return null
}
