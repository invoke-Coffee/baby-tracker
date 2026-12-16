import type { components } from './api-types'

export type Diaper = components['schemas']['Diaper']
export type Kind = Diaper['kind']
export type Color = NonNullable<Diaper['color']>
export type Consistency = NonNullable<Diaper['consistency']>

export const KINDS: { kind: Kind; label: string; icon: string }[] = [
  { kind: 'wet', label: 'Wet', icon: '💧' },
  { kind: 'dirty', label: 'Dirty', icon: '💩' },
  { kind: 'both', label: 'Both', icon: '💧💩' },
]

export const COLORS: { color: Color; label: string; swatch: string }[] = [
  { color: 'black', label: 'Black (meconium)', swatch: '#2b2622' },
  { color: 'green', label: 'Green', swatch: '#6b7d2a' },
  { color: 'yellow', label: 'Yellow', swatch: '#d9a62e' },
  { color: 'brown', label: 'Brown', swatch: '#7a4e22' },
  { color: 'red', label: 'Red', swatch: '#a8322b' },
  { color: 'pale', label: 'Pale, white or clay', swatch: '#e3dcc6' },
]

export const CONSISTENCIES: Consistency[] = ['watery', 'seedy', 'soft', 'formed', 'hard']

export const PALE_NOTICE =
  'Pale, white or clay-coloured stool can be a sign of a liver problem. Tell the baby’s doctor today.'
export const RED_NOTICE = 'Red or black stool after the first days can mean blood. Call the baby’s doctor.'

export function kindLabel(k: Kind): string {
  return k === 'both' ? 'Wet and dirty' : (KINDS.find((x) => x.kind === k)?.label ?? k)
}

export function describeDiaper(d: Pick<Diaper, 'kind' | 'color' | 'consistency'>): string {
  const parts = [`${kindLabel(d.kind)} diaper`]
  if (d.color) parts.push(COLORS.find((c) => c.color === d.color)?.label.toLowerCase() ?? d.color)
  if (d.consistency) parts.push(d.consistency)
  return parts.join(' · ')
}

/** A wet diaper has no stool: drop the colour and consistency the form hid. */
export function cleanDiaper<T extends { kind: Kind; color?: Color | null; consistency?: Consistency | null }>(f: T): T {
  return f.kind === 'wet' ? { ...f, color: null, consistency: null } : f
}
