import { useInfiniteQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { api, call, describe } from '../api'
import { useChild } from '../child'
import { EditRecord } from '../components/EditRecord'
import { PastSleepSheet } from '../components/PastSleepSheet'
import { useActions } from '../actions'
import { describeDiaper, type Kind } from '../diapers'
import { bottleTotal } from '../bottle'
import { describeEntry, doseAmount, entryNote, MEASURES, measureValue, sideLabel, type Entry, type Fmt, type MeasurementType, type Side } from '../records'
import { useFeatures, useFmt, useSettings } from '../settings'
import { useOutbox } from '../sync'
import { clock, dayKey, dayLabel } from '../time'
import { temperature, volume } from '../units'
import { useNames } from '../users'
import type { Queued } from '../outbox'

type Row = { id: string; at: string; entry: Entry | null; pendingText?: string }

const CREATE = /^\/api\/v1\/(diapers|feeds|sleeps|pumps|medication-doses|temperatures|baths|measurements)(\/start)?$/

/** A queued create or start, described from its body. */
function queuedRow(q: Queued, childId: string, fmt: Fmt): Row | null {
  const m = CREATE.exec(q.path)
  if (!m) return null
  const b = q.body
  const unit = fmt.unit
  // A dose names its medicine, not the child; this child's medicines are in `fmt`.
  const med = m[1] === 'medication-doses' ? fmt.meds.get(String(b.medication_id)) : undefined
  if (m[1] === 'medication-doses' ? med?.child_id !== childId : m[1] !== 'pumps' && b.child_id !== childId) return null
  const at = String(b.at ?? b.started_at ?? b.given_at ?? b.taken_at ?? b.bathed_at ?? b.measured_at ?? q.queuedAt)
  let text: string
  switch (m[1]) {
    case 'diapers':
      text = describeDiaper({ kind: b.kind as Kind, color: null, consistency: null })
      break
    case 'feeds':
      text = b.kind === 'bottle' ? `Bottle · ${volume(bottleTotal(b), unit)}` : `Breast feed${b.side ? ` · ${sideLabel(b.side as Side)}` : ''}`
      break
    case 'sleeps':
      text = m[2] ? 'Sleep · asleep now' : 'Sleep'
      break
    case 'medication-doses':
      text = `${med!.name} · ${doseAmount(Number(b.dose), med!.dose_unit)}`
      break
    case 'measurements': {
      const t = b.type as MeasurementType
      text = `${MEASURES.find((x) => x.type === t)?.label} · ${measureValue(t, Number(b.value), fmt)}`
      break
    }
    case 'temperatures':
      text = `Temperature · ${temperature(Number(b.temp_cc), fmt.temp)}`
      break
    case 'baths':
      text = 'Bath'
      break
    default:
      text = 'Pump'
  }
  return { id: q.id, at, entry: null, pendingText: text }
}

export default function Timeline() {
  const { child } = useChild()
  const names = useNames()
  const fmt = useFmt(child?.id)
  const actions = useActions(child?.id, fmt.unit, fmt.temp)
  const pages = useInfiniteQuery({
    queryKey: ['timeline', child?.id],
    enabled: !!child,
    initialPageParam: undefined as string | undefined,
    queryFn: ({ pageParam }) =>
      call(
        api.GET('/api/v1/children/{id}/timeline', {
          params: { path: { id: child!.id }, query: { limit: 50, cursor: pageParam } },
        }),
      ),
    getNextPageParam: (last) => last.next_cursor ?? undefined,
  })
  const queued = useOutbox().pending
  const [editing, setEditing] = useState<Entry | null>(null)
  const [pastSleep, setPastSleep] = useState(false)
  const sleepOn = useFeatures().sleep
  // Days and times in the household's zone, like stats and trends.
  const tz = useSettings().data?.time_zone

  if (!child) return <p className="center muted">No child yet.</p>
  const server = (pages.data?.pages ?? []).flatMap((p) => p.items)
  const known = new Set(server.map((e) => e.id))
  const rows: Row[] = [
    ...queued.map((q) => queuedRow(q, child.id, fmt)).filter((r): r is Row => !!r && !known.has(r.id)),
    ...server.map((e) => ({ id: e.id, at: e.at, entry: e })),
  ].sort((a, b) => b.at.localeCompare(a.at))

  const days: { key: string; label: string; rows: Row[] }[] = []
  for (const r of rows) {
    const key = dayKey(r.at, tz)
    if (days.at(-1)?.key !== key) days.push({ key, label: dayLabel(r.at, undefined, tz), rows: [] })
    days.at(-1)!.rows.push(r)
  }

  return (
    <main className="page">
      <div className="row-between">
        <h1>Timeline</h1>
        {sleepOn && <button onClick={() => setPastSleep(true)}>Add past sleep</button>}
      </div>
      {pages.isError && <p className="error">{describe(pages.error)}</p>}
      {rows.length === 0 && !pages.isPending && <p className="muted">Nothing logged yet.</p>}
      {days.map((d) => (
        <section key={d.key}>
          <h2 className="day">{d.label}</h2>
          <ul className="entries">
            {d.rows.map((r) => (
              <li key={r.id}>
                <button data-id={r.id} className={`entry ${r.entry?.type ?? ''}`} disabled={!r.entry} onClick={() => r.entry && setEditing(r.entry)}>
                  <span className="when">{clock(r.at, tz)}</span>
                  <span className="what">
                    {r.entry ? describeEntry(r.entry, fmt) : r.pendingText}
                    {r.entry && entryNote(r.entry) && <span className="muted small"> · {entryNote(r.entry)}</span>}
                  </span>
                  <span className="who muted small">
                    {r.entry ? (names.get(r.entry.type === 'pump' ? r.entry.data.pumped_by : r.entry.data.created_by) ?? '') : 'waiting to send'}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      ))}
      {pages.hasNextPage && (
        <button onClick={() => pages.fetchNextPage()} disabled={pages.isFetchingNextPage}>
          Show older
        </button>
      )}
      {editing && <EditRecord entry={editing} fmt={fmt} onClose={() => setEditing(null)} />}
      <PastSleepSheet open={pastSleep} onClose={() => setPastSleep(false)} actions={actions} />
    </main>
  )
}
