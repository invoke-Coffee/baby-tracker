import type { MedStatus } from './records'
import { clock, dayKey } from './time'

type Q = { path: string; body: Record<string, unknown>; queuedAt: string }

export type MedView = {
  status: MedStatus
  lastGivenAt: string | null
  /** In the future, or null when a dose is allowed now. */
  nextAt: string | null
  givenToday: boolean
  /** The newest dose is still in the outbox. */
  pending: boolean
}

export const DOSES_PATH = '/api/v1/medication-doses'

/**
 * A medicine as the phone should show it: the server's status, plus any
 * doses still waiting to send. A queued dose moves the gap on; the daily
 * limit is left to the server (it needs the full 24 hours of doses).
 * `isToday` decides "today" for queued doses (the server decides once sent).
 */
export function medView(s: MedStatus, queued: readonly Q[], now: number, isToday: (iso: string) => boolean): MedView {
  const mine = queued
    .filter((q) => q.path === DOSES_PATH && q.body.medication_id === s.medication.id)
    .map((q) => String(q.body.given_at ?? q.queuedAt))
    .sort()
  const newestQueued = mine.at(-1) ?? null
  const server = s.last_given_at ?? null
  const pending = !!newestQueued && (!server || newestQueued > server)
  const lastGivenAt = pending ? newestQueued : server
  let nextAt = s.next_allowed_at ?? null
  const gap = s.medication.min_gap_minutes
  if (pending && gap) {
    const byGap = new Date(Date.parse(newestQueued!) + gap * 60_000).toISOString()
    if (!nextAt || byGap > nextAt) nextAt = byGap
  }
  if (nextAt && Date.parse(nextAt) <= now) nextAt = null
  return { status: s, lastGivenAt, nextAt, givenToday: s.given_today || mine.some(isToday), pending }
}

/** "Next dose after 02:30", with the day if it isn't today. */
export function nextText(nextAt: string, now = Date.now(), lead: 'Next' | 'next' = 'Next'): string {
  const same = dayKey(nextAt) === dayKey(new Date(now).toISOString())
  const day = same ? '' : ` ${new Date(nextAt).toLocaleDateString([], { weekday: 'short' })}`
  return `${lead} dose after ${clock(nextAt)}${day}`
}
