import { expect, it } from 'vitest'
import { describeDiaper } from './diapers'

it('describes diapers in plain words', () => {
  expect(describeDiaper({ kind: 'wet', color: null, consistency: null })).toBe('Wet diaper')
  expect(describeDiaper({ kind: 'both', color: 'pale', consistency: 'soft' })).toBe('Wet and dirty diaper · pale, white or clay · soft')
})
