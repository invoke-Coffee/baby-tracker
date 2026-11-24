import 'fake-indexeddb/auto'
import { expect, it } from 'vitest'
import type { Queued } from './outbox'
import type { ActiveTimer } from './records'
import { mergeTimers } from './timers'

const server: ActiveTimer = {
  type: 'sleep',
  id: 's1',
  started_at: '2026-11-24T01:00:00Z',
  started_by: 'u1',
  overdue: false,
  limit_minutes: 840,
  side: null,
  sleep_kind: 'night',
}
const q = (id: string, path: string, body: Record<string, unknown>): Queued => ({ id, path, body, queuedAt: '2026-11-24T02:00:00Z' })

it('adds queued starts and hides queued stops', () => {
  const pending = [
    q('f1', '/api/v1/feeds/start', { id: 'f1', child_id: 'c', side: 'left', started_at: '2026-11-24T01:50:00Z' }),
    q('p1', '/api/v1/pumps/start', { id: 'p1' }),
    q('f2', '/api/v1/feeds/start', { id: 'f2', child_id: 'other', side: 'left' }),
    q('stop:s1', '/api/v1/sleeps/s1/stop', {}),
  ]
  const t = mergeTimers([server], pending, 'c', 'me')
  expect(t.map((x) => [x.type, x.id, x.pending])).toEqual([
    ['feed', 'f1', true],
    ['pump', 'p1', true],
  ])
  expect(t[0].side).toBe('left')
  expect(t[1].started_at).toBe('2026-11-24T02:00:00Z')
})

it('does not double a start the server already has', () => {
  const t = mergeTimers([server], [q('s1', '/api/v1/sleeps/start', { id: 's1', child_id: 'c' })], 'c', 'me')
  expect(t).toHaveLength(1)
  expect(t[0].pending).toBe(false)
})
