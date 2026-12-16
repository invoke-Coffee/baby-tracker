import { Link } from 'react-router'
import { medView, nextText } from '../meds'
import { useNow } from '../now'
import { describeDiaper, type Diaper, type Kind } from '../diapers'
import { bottleTotal } from '../bottle'
import { sideLabel, type Side, type Status } from '../records'
import { useOutbox } from '../sync'
import { clock, dayKey, dayLabel, since } from '../time'
import type { Timer } from '../timers'
import { useFeatures } from '../settings'
import { temperature, volume, type TempUnit, type VolumeUnit } from '../units'


const ago = (iso: string, now: number) => {
  const s = since(iso, now)
  return s === 'just now' ? s : `${s} ago`
}

type Q = { path: string; body: Record<string, unknown> }
/** The newest queued entry matching `pred`, by its own time field. */
function newestQueued(pending: readonly Q[], pred: (q: Q) => boolean, time: string): Q | undefined {
  return pending.filter(pred).sort((a, b) => String(b.body[time] ?? '').localeCompare(String(a.body[time] ?? '')))[0]
}

/** A pump's amount: the total, or left plus right; `null` when none was logged. */
function pumpedMl(b: { total_ml?: unknown; left_ml?: unknown; right_ml?: unknown }): number | null {
  if (b.total_ml != null) return Number(b.total_ml)
  if (b.left_ml == null && b.right_ml == null) return null
  return Number(b.left_ml ?? 0) + Number(b.right_ml ?? 0)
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
  temp,
  names,
  myId,
}: {
  childId: string
  status: Status | undefined
  timers: Timer[]
  unit: VolumeUnit
  temp: TempUnit
  names?: Map<string, string>
  myId?: string
}) {
  const now = useNow()
  const on = useFeatures()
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
      text: b.kind === 'bottle' ? `Bottle ${volume(bottleTotal(b), unit)}` : b.side ? `${sideLabel(b.side as 'left' | 'right')} side` : 'Breast',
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
      ? {
          at: String(qDiaper.body.at),
          kind: qDiaper.body.kind as Kind,
          color: (qDiaper.body.color ?? null) as Diaper['color'],
          consistency: (qDiaper.body.consistency ?? null) as Diaper['consistency'],
          pending: true,
        }
      : sd && { ...sd, pending: false }

  // Last bath: the server's, unless a queued one is newer.
  const qBath = newestQueued(pending, (q) => mine(q) && q.path === '/api/v1/baths', 'bathed_at')
  const sb = status?.last_bath
  const bath =
    qBath && (!sb || String(qBath.body.bathed_at) > sb.bathed_at)
      ? { at: String(qBath.body.bathed_at), pending: true }
      : sb && { at: sb.bathed_at, pending: false }

  // Last pump, the household's: a running one, else the newest logged (queued or not).
  const pumpingNow = timers.find((t) => t.type === 'pump')
  // A past pump, or one started and stopped while offline.
  const qPump = newestQueued(pending, (q) => q.path === '/api/v1/pumps' || (q.path === '/api/v1/pumps/start' && pending.some((p) => p.path === `/api/v1/pumps/${q.body.id}/stop`)), 'started_at')
  const qPumpStop = qPump && pending.find((p) => p.path === `/api/v1/pumps/${qPump.body.id}/stop`)
  const sp = status?.last_pump
  const queuedStop = sp && newestQueued(pending, (q) => q.path === `/api/v1/pumps/${sp.id}/stop`, 'ended_at')
  const pump =
    qPump && (!sp || String(qPump.body.started_at) > sp.started_at)
      ? { at: String(qPump.body.started_at), ml: pumpedMl(qPumpStop ? qPumpStop.body : qPump.body), by: myId, pending: true }
      : sp && { at: sp.started_at, ml: pumpedMl(queuedStop ? queuedStop.body : sp), by: sp.pumped_by, pending: !!queuedStop }
  // Name the pumper unless it's you.
  const pumper = (id: string | null | undefined) => (id && id !== myId ? names?.get(id) : undefined)

  // Medicines: daily ones as done / not yet; others when given recently or waiting on a limit.
  const today = dayKey(new Date(now).toISOString())
  const meds = (status?.medications ?? []).map((m) => medView(m, pending, now, (iso) => dayKey(iso) === today))
  const medLines = meds
    .filter((v) => v.status.medication.daily || v.nextAt || (v.lastGivenAt && now - Date.parse(v.lastGivenAt) < 24 * 3600_000))
    .map((v) => {
      const m = v.status.medication
      if (m.daily) return { id: m.id, text: `${m.name}: ${v.givenToday ? 'done today' : 'not yet today'}`, warn: !v.givenToday }
      const last = v.lastGivenAt ? `${m.name} ${ago(v.lastGivenAt, now)}` : m.name
      return { id: m.id, text: v.nextAt ? `${last} · ${nextText(v.nextAt, now, 'next')}` : last, warn: false }
    })
  const t = status?.last_temperature
  const recentTemp = t && now - Date.parse(t.taken_at) < 24 * 3600_000 ? t : null

  return (
    <section className="strip" aria-label="Status">
      {(on.breastfeeding || on.bottles) && (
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
      )}
      {(on.sleep || sleeping) && (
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
      )}
      {on.diapers && (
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
      )}
      {on.pumping && (
        <div className="stat">
          <span className="label">{pumpingNow ? 'Pumping' : 'Last pumped'}</span>
          {pumpingNow ? (
            <>
              <strong>{since(pumpingNow.started_at, now)}</strong>
              <span className="muted small">
                {pumper(pumpingNow.started_by) ? `${pumper(pumpingNow.started_by)} · ` : ''}started {clock(pumpingNow.started_at)}
              </span>
            </>
          ) : pump ? (
            <>
              <strong>{ago(pump.at, now)}</strong>
              <span className="muted small">
                {[pump.ml == null ? 'No amount' : volume(pump.ml, unit), pumper(pump.by)].filter(Boolean).join(' · ')}
                {pump.pending && ' · waiting to send'}
              </span>
            </>
          ) : (
            <strong className="muted">{status ? 'None yet' : '…'}</strong>
          )}
        </div>
      )}
      {on.baths && (
        <div className="stat">
          <span className="label">Last bath</span>
          {bath ? (
            <>
              <strong>{ago(bath.at, now)}</strong>
              <span className="muted small">
                {dayLabel(bath.at, new Date(now))}, {clock(bath.at)}
                {bath.pending && ' · waiting to send'}
              </span>
            </>
          ) : (
            <strong className="muted">{status ? 'None yet' : '…'}</strong>
          )}
        </div>
      )}
      {status?.milk_stash_ml != null && (
        <Link to="/stash" className="stat stat-link">
          <span className="label">Milk stash</span>
          <strong>{volume(Number(status.milk_stash_ml), unit)}</strong>
          <span className="muted small">Pumped less breast-milk bottles</span>
        </Link>
      )}
      {(medLines.length > 0 || recentTemp) && (
        <div className="stat">
          <span className="label">{medLines.length ? 'Medicine' : 'Temperature'}</span>
          {medLines.map((l) => (
            <span key={l.id} className={l.warn ? 'small' : 'muted small'}>
              {l.text}
            </span>
          ))}
          {recentTemp && (
            <span className="muted small">
              {temperature(recentTemp.temp_cc, temp)} {dayKey(recentTemp.taken_at) === today ? 'at' : 'yesterday'} {clock(recentTemp.taken_at)}
            </span>
          )}
        </div>
      )}
    </section>
  )
}
