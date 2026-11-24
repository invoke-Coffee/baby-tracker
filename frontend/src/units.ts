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
