import { useQuery } from '@tanstack/react-query'
import { api, call } from './api'
import type { Queued } from './outbox'
import type { ActiveTimer, Side } from './records'
import { useOutbox } from './sync'

export type Timer = {
  type: ActiveTimer['type']
  id: string
  started_at: string
  started_by: string | null
  overdue: boolean
  limit_minutes: number
  side: Side | null
  sleep_kind: ActiveTimer['sleep_kind'] | null
  /** Started on this phone and not sent yet. */
  pending: boolean
}

export function useStatus(childId: string | undefined) {
  return useQuery({
    queryKey: ['status', childId],
    enabled: !!childId,
    queryFn: () => call(api.GET('/api/v1/children/{id}/status', { params: { path: { id: childId! } } })),
    refetchInterval: 60_000, // keeps "overdue" fresh
  })
}

const START = /^\/api\/v1\/(sleeps|feeds|pumps)\/start$/
const TYPE = { sleeps: 'sleep', feeds: 'feed', pumps: 'pump' } as const

/** Running timers: the server's, plus starts still queued, minus queued stops. */
export function mergeTimers(server: ActiveTimer[], pending: readonly Queued[], childId: string, me: string): Timer[] {
  const stopped = new Set(pending.filter((q) => q.id.startsWith('stop:')).map((q) => q.id.slice(5)))
  const out: Timer[] = server.map((t) => ({ ...t, side: t.side ?? null, sleep_kind: t.sleep_kind ?? null, pending: false }))
  for (const q of pending) {
    const m = START.exec(q.path)
    if (!m) continue
    const type = TYPE[m[1] as keyof typeof TYPE]
    if (type !== 'pump' && q.body.child_id !== childId) continue
    if (out.some((t) => t.id === q.id)) continue
    out.push({
      type,
      id: q.id,
      started_at: (q.body.started_at as string) ?? q.queuedAt,
      started_by: me,
      overdue: false,
      limit_minutes: 0,
      side: (q.body.side as Side) ?? null,
      sleep_kind: null,
      pending: true,
    })
  }
  return out.filter((t) => !stopped.has(t.id))
}

export function useTimers(childId: string | undefined, me: string) {
  const status = useStatus(childId)
  const pending = useOutbox().pending
  const timers = childId ? mergeTimers(status.data?.active_timers ?? [], pending, childId, me) : []
  return { status, timers }
}

/** The "N min earlier" steps that keep a stop after its start. */
export function earlierSteps(from: string, notBefore?: string): number[] {
  return [5, 10, 15].filter((m) => !notBefore || Date.parse(from) - m * 60_000 >= Date.parse(notBefore))
}
