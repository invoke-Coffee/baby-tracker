import { describe, expect, it } from 'vitest'
import { pickChild } from './child'

const a = { id: 'a', name: 'Robin' }
const b = { id: 'b', name: 'Sam' }

describe('pickChild', () => {
  it('is the chosen child', () => expect(pickChild([a, b], 'b')).toBe(b))
  it('falls back to the oldest when nothing, or someone gone, was chosen', () => {
    expect(pickChild([a, b], null)).toBe(a)
    expect(pickChild([a, b], 'gone')).toBe(a)
  })
  it('is nothing without children', () => expect(pickChild([], 'a')).toBeUndefined())
})
