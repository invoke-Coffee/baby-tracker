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
