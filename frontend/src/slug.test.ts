import { describe, expect, it } from 'vitest'
import { describeTestResult, readingValue, type TestResult, type TestType } from './records'
import { slug } from './slug'

describe('slug', () => {
  it('makes a key', () => {
    expect(slug('Vitamin B12')).toBe('vitamin_b12')
    expect(slug('  Ferritin (serum) ')).toBe('ferritin_serum')
    expect(slug('Hémoglobine')).toBe('hemoglobine')
  })
})

describe('describeTestResult', () => {
  const r = (key: string, label: string, kind: 'number' | 'pass_fail', unit?: string) => ({ id: key, key, label, result_kind: kind, unit, sort_order: 0 })
  const bili = { id: 'b', key: 'bilirubin', name: 'Bilirubin', readings: [r('value', 'Bilirubin', 'number', 'µmol/L')] } as unknown as TestType
  const hearing = { id: 'h', key: 'hearing', name: 'Hearing', readings: [r('left_ear', 'Left ear', 'pass_fail'), r('right_ear', 'Right ear', 'pass_fail')] } as unknown as TestType
  const tests = new Map([
    ['b', bili],
    ['h', hearing],
  ])
  it('shows bilirubin at its age in hours', () => {
    const t = { test_type_id: 'b', values: [{ reading_key: 'value', numeric_value: 180 }], age_hours: 36 } as TestResult
    expect(describeTestResult(t, { tests })).toBe('Bilirubin · 180 µmol/L · at 36 h')
  })
  it('names each reading when there are several', () => {
    const t = { test_type_id: 'h', values: [{ reading_key: 'left_ear', passed: true }, { reading_key: 'right_ear', passed: false }], age_hours: 20 } as TestResult
    expect(describeTestResult(t, { tests })).toBe('Hearing · Left ear pass, Right ear not passed')
  })
  it('shows a bare number without a unit', () => {
    expect(readingValue({ result_kind: 'score', unit: null }, { numeric_value: 9 })).toBe('9')
  })
})
