import type { components } from './api-types'

export type Units = components['schemas']['Units']
export type VolumeUnit = Units['volume']

const ML_PER_OZ = 29.5735

/** "90 ml" or "3 oz" (to a tenth). */
export function volume(ml: number, unit: VolumeUnit = 'ml'): string {
  if (unit === 'oz') return `${Math.round((ml / ML_PER_OZ) * 10) / 10} oz`
  return `${ml} ml`
}

/** A number typed in the household unit, back to whole ml. */
export function toMl(value: number, unit: VolumeUnit = 'ml'): number {
  return Math.round(unit === 'oz' ? value * ML_PER_OZ : value)
}

/** The number to show in an input, in the household unit. */
export function fromMl(ml: number, unit: VolumeUnit = 'ml'): number {
  return unit === 'oz' ? Math.round((ml / ML_PER_OZ) * 10) / 10 : ml
}

export type TempUnit = Units['temperature']

/** Hundredths of °C to the household unit, to a tenth. */
export function fromCc(cc: number, unit: TempUnit = 'c'): number {
  const v = unit === 'f' ? (cc * 9) / 500 + 32 : cc / 100
  return Math.round(v * 10) / 10
}

/** A temperature typed in the household unit, to hundredths of °C. */
export function toCc(value: number, unit: TempUnit = 'c'): number {
  return Math.round(unit === 'f' ? ((value - 32) * 500) / 9 : value * 100)
}

/** "37.5 °C" or "99.5 °F". */
export function temperature(cc: number, unit: TempUnit = 'c'): string {
  return `${fromCc(cc, unit).toFixed(1)} °${unit === 'f' ? 'F' : 'C'}`
}

export type WeightUnit = Units['weight']
export type LengthUnit = Units['length']

const G_PER_LB = 453.59237
const MM_PER_IN = 25.4

/** "3.4 kg" (to 10 g), "3400 g", or "7 lb 8 oz" (to the ounce). */
export function weight(g: number, unit: WeightUnit = 'kg'): string {
  if (unit === 'g') return `${Math.round(g)} g`
  if (unit === 'kg') return `${(Math.round(g / 10) / 100).toString()} kg`
  const { lb, oz } = toLbOz(g)
  return `${lb} lb ${oz} oz`
}

/** Whole pounds and ounces, never "16 oz". */
export function toLbOz(g: number): { lb: number; oz: number } {
  const totalOz = Math.round((g / G_PER_LB) * 16)
  return { lb: Math.floor(totalOz / 16), oz: totalOz % 16 }
}

export function fromLbOz(lb: number, oz: number): number {
  return Math.round((lb + oz / 16) * G_PER_LB)
}

/** "50.5 cm" or "19.9 in", to a millimetre or a tenth of an inch. */
export function length(mm: number, unit: LengthUnit = 'cm'): string {
  return unit === 'in' ? `${Math.round((mm / MM_PER_IN) * 10) / 10} in` : `${Math.round(mm) / 10} cm`
}

/** A length typed in the household unit (cm or in), to whole millimetres. */
export function toMm(value: number, unit: LengthUnit = 'cm'): number {
  return Math.round(unit === 'in' ? value * MM_PER_IN : value * 10)
}

export function fromMm(mm: number, unit: LengthUnit = 'cm'): number {
  return unit === 'in' ? Math.round((mm / MM_PER_IN) * 10) / 10 : mm / 10
}

/**
 * The stored value, unless the user changed the rounded text it was shown as:
 * re-reading "9 lb 8 oz" would move 4295 g to 4309 g.
 */
export function unlessEdited<T>(text: string, shown: string, original: T, parse: () => T): T {
  return text === shown ? original : parse()
}

/** A typed number: null when empty, undefined when it isn't one. Takes a decimal comma. */
export function parseNum(s: string): number | null | undefined {
  const t = s.trim().replace(',', '.')
  if (t === '') return null
  const n = Number(t)
  return Number.isFinite(n) ? n : undefined
}
