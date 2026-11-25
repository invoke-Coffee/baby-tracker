import type { MeasurementType } from './records'
import type { LengthUnit, WeightUnit } from './units'

/** "1st", "22nd", "13th". */
export function ordinal(n: number): string {
  const t = n % 100
  if (t >= 11 && t <= 13) return `${n}th`
  return `${n}${['th', 'st', 'nd', 'rd'][n % 10] ?? 'th'}`
}

/** "50th percentile", with the tails said plainly. */
export function percentileText(p: number | null | undefined): string {
  if (p == null) return 'outside the WHO tables for this age'
  if (p < 1) return 'below the 1st percentile'
  if (p > 99) return 'above the 99th percentile'
  return `${ordinal(Math.round(p))} percentile`
}

/** Axis label for an age in days: weeks for the first four months, then months. */
export function ageLabel(days: number, span: number): string {
  if (span <= 130) return `${Math.round(days / 7)} wk`
  return `${Math.round(days / 30.4375)} mo`
}

/** Evenly spaced ticks: every week, two weeks, month or two months. */
export function ageTicks(max: number): number[] {
  const step = max <= 70 ? 7 : max <= 130 ? 14 : max <= 400 ? 30.4375 : 60.875
  const out: number[] = []
  for (let a = 0; a <= max; a += step) out.push(Math.round(a))
  return out
}

/** The unit a chart is drawn in, and the conversion from grams or millimetres. */
export function chartUnit(type: MeasurementType, w: WeightUnit, l: LengthUnit): { unit: string; from: (v: number) => number } {
  if (type === 'weight_g') return w === 'lb_oz' ? { unit: 'lb', from: (g) => g / 453.59237 } : { unit: 'kg', from: (g) => g / 1000 }
  return l === 'in' ? { unit: 'in', from: (mm) => mm / 25.4 } : { unit: 'cm', from: (mm) => mm / 10 }
}

/** The server's accepted ranges: grams and millimetres. */
export const RANGES: Record<MeasurementType, [number, number]> = {
  weight_g: [300, 40_000],
  length_mm: [200, 1300],
  head_mm: [200, 600],
}

export const inRange = (t: MeasurementType, v: number | null) => v == null || (Number.isFinite(v) && v >= RANGES[t][0] && v <= RANGES[t][1])
