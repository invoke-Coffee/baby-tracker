import { expect, it } from 'vitest'
import { DOSES_PATH, medView } from './meds'
import type { MedStatus } from './records'

const med = (over: Partial<MedStatus['medication']> = {}): MedStatus['medication'] => ({
  id: 'm1',
  child_id: 'c1',
  name: 'Acetaminophen',
  dose: 2.5,
  dose_unit: 'ml',
  daily: false,
  min_gap_minutes: 240,
  max_per_day: null,
  archived_at: null,
  created_at: '2026-11-24T00:00:00Z',
  updated_at: '2026-11-24T00:00:00Z',
  ...over,
})
const NOW = Date.parse('2026-11-24T12:00:00Z')
const today = (iso: string) => iso.startsWith('2026-11-24')
const q = (given_at: string, medication_id = 'm1') => ({ path: DOSES_PATH, body: { medication_id, given_at }, queuedAt: given_at })

it('uses the server status when nothing is queued', () => {
  const s: MedStatus = { medication: med(), last_given_at: '2026-11-24T10:00:00Z', next_allowed_at: '2026-11-24T14:00:00Z', given_today: true }
  expect(medView(s, [], NOW, today)).toMatchObject({ lastGivenAt: '2026-11-24T10:00:00Z', nextAt: '2026-11-24T14:00:00Z', pending: false })
  // Once the time has passed, it's allowed now.
  expect(medView(s, [], Date.parse('2026-11-24T14:00:00Z'), today).nextAt).toBeNull()
})

it('counts a queued dose before the server has it', () => {
  const s: MedStatus = { medication: med(), last_given_at: '2026-11-24T05:00:00Z', next_allowed_at: null, given_today: false }
  const v = medView(s, [q('2026-11-24T11:30:00Z'), q('2026-11-24T11:00:00Z', 'other')], NOW, today)
  expect(v).toMatchObject({ lastGivenAt: '2026-11-24T11:30:00Z', nextAt: '2026-11-24T15:30:00.000Z', givenToday: true, pending: true })
  // No gap set: nothing to wait for.
  const free = medView({ ...s, medication: med({ min_gap_minutes: null }) }, [q('2026-11-24T11:30:00Z')], NOW, today)
  expect(free.nextAt).toBeNull()
})
