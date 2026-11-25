import { useEffect, useState } from 'react'
import { describeDiaper, type Kind } from '../diapers'
import { sideLabel, type Side, type Status } from '../records'
import { useOutbox } from '../sync'
import { since } from '../time'
import type { Timer } from '../timers'
import { volume, type VolumeUnit } from '../units'

/** Re-render every 30 s so "x min ago" stays true. */
function useNow() {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 30_000)
    return () => clearInterval(t)
  }, [])
  return now
}

const ago = (iso: string, now: number) => {
  const s = since(iso, now)
  return s === 'just now' ? s : `${s} ago`
}

type Q = { path: string; body: Record<string, unknown> }
/** The newest queued entry matching `pred`, by its own time field. */
function newestQueued(pending: readonly Q[], pred: (q: Q) => boolean, time: string): Q | undefined {
  return pending.filter(pred).sort((a, b) => String(b.body[time] ?? '').localeCompare(String(a.body[time] ?? '')))[0]
}

/** "Left side", or "L → R → L" when it changed sides. */
function sideTrail(sides: Side[]): string {
  const runs = sides.filter((s, i) => s !== sides[i - 1])
  return runs.length === 1 ? `${sideLabel(runs[0])} side` : runs.map((s) => sideLabel(s)[0]).join(' → ')
}

export function StatusStrip({
  childId,
  status,
  timers,
  unit,
}: {
  childId: string
  status: Status | undefined
  timers: Timer[]
  unit: VolumeUnit
}) {
  const now = useNow()
  const pending = useOutbox().pending
  const mine = (q: Q) => q.body.child_id === childId

  // Last feed: the server's, unless a queued one is newer.
  const qFeed = newestQueued(pending, (q) => mine(q) && (q.path === '/api/v1/feeds/start' || q.path === '/api/v1/feeds'), 'started_at')
  const server = status?.last_feed
  let feed: { at: string; text: string; pending: boolean } | null = null
  if (qFeed && (!server || String(qFeed.body.started_at) > server.started_at)) {
    const b = qFeed.body
    feed = {
      at: String(b.started_at),
      text: b.kind === 'bottle' ? `Bottle ${volume(Number(b.amount_ml), unit)}` : b.side ? `${sideLabel(b.side as 'left' | 'right')} side` : 'Breast',
      pending: true,
    }
  } else if (server) {
    const segs = server.segments
    feed = {
      at: server.started_at,
      text:
        server.kind === 'bottle'
          ? `Bottle ${volume(server.amount_ml ?? 0, unit)}`
          : segs.length
            ? sideTrail(segs.map((s) => s.side))
            : 'Breast',
      pending: false,
    }
  }

  // Sleep: a running sleep timer (server or queued) means asleep.
  const sleeping = timers.find((t) => t.type === 'sleep')
  const qWoke = newestQueued(pending, (q) => /^\/api\/v1\/sleeps\/[^/]+\/stop$/.test(q.path), 'ended_at')
  const awakeSince = sleeping ? null : (qWoke?.body.ended_at as string | undefined) ?? (status?.sleep.state === 'awake' ? status.sleep.since : null)

  // Last diaper, as before.
  const qDiaper = newestQueued(pending, (q) => mine(q) && q.path === '/api/v1/diapers', 'at')
  const sd = status?.last_diaper
  const diaper =
    qDiaper && (!sd || String(qDiaper.body.at) > sd.at)
      ? { at: String(qDiaper.body.at), kind: qDiaper.body.kind as Kind, color: null, consistency: null, pending: true }
      : sd && { ...sd, pending: false }

  return (
    <section className="strip" aria-label="Status">
      <div className="stat">
        <span className="label">Last feed</span>
        {feed ? (
          <>
            <strong>{ago(feed.at, now)}</strong>
            <span className="muted small">
              {feed.text}
              {feed.pending && ' · waiting to send'}
            </span>
          </>
        ) : (
          <strong className="muted">{status ? 'None yet' : '…'}</strong>
        )}
      </div>
      <div className="stat">
        <span className="label">{sleeping ? 'Asleep' : 'Awake'}</span>
        {sleeping ? (
          <strong>{since(sleeping.started_at, now)}</strong>
        ) : awakeSince ? (
          <strong>{since(awakeSince, now)}</strong>
        ) : (
          <strong className="muted">{status ? 'No sleeps yet' : '…'}</strong>
        )}
      </div>
      <div className="stat">
        <span className="label">Last diaper</span>
        {diaper ? (
          <>
            <strong>{ago(diaper.at, now)}</strong>
            <span className="muted small">
              {describeDiaper(diaper)}
              {diaper.pending && ' · waiting to send'}
            </span>
          </>
        ) : (
          <strong className="muted">{status ? 'None yet' : '…'}</strong>
        )}
      </div>
    </section>
  )
}
