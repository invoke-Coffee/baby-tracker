import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { Link, useParams } from 'react-router'
import { CartesianGrid, ReferenceArea, ResponsiveContainer, Scatter, ScatterChart, Tooltip, XAxis, YAxis } from 'recharts'
import { api, call, describe } from '../api'
import { useChild } from '../child'
import { EditRecord } from '../components/EditRecord'
import { readingValue, type Entry, type Reading, type TestResult } from '../records'
import { useFmt } from '../settings'

const AXIS = { stroke: 'var(--muted)', fontSize: 12, tickLine: false }
const TIP = { contentStyle: { background: 'var(--card)', border: '1px solid var(--line)', borderRadius: 10, color: 'var(--fg)' }, labelStyle: { color: 'var(--fg)' } }
const day = (iso: string) => new Date(iso).toLocaleDateString([], { month: 'short', day: 'numeric' })

/** One test type for the child: a chart per number reading, a dated list for pass or fail. */
export default function TestTypePage() {
  const { typeId } = useParams()
  const { child } = useChild()
  const fmt = useFmt(child?.id)
  const type = typeId ? fmt.tests.get(typeId) : undefined
  const [editing, setEditing] = useState<Entry | null>(null)
  const results = useQuery({
    queryKey: ['test-results', child?.id, typeId],
    enabled: !!child && !!typeId,
    queryFn: () => call(api.GET('/api/v1/children/{id}/test-results', { params: { path: { id: child!.id }, query: { test_type_id: typeId } } })),
  })
  if (!child || !type) return <p className="center muted">Loading…</p>
  const items = results.data?.items ?? []
  const bili = type.key === 'bilirubin'
  return (
    <main className="page">
      <Link to="/health" className="back">
        ← Health
      </Link>
      <h1>{type.name}</h1>
      {bili ? (
        <p className="notice">
          Bilirubin has no single normal range: the level that needs treatment depends on the baby’s age in hours, gestational age and risk factors. Each value is shown at
          the baby’s age in hours; read it with your doctor.
        </p>
      ) : (
        type.description && <p className="muted">{type.description}</p>
      )}
      {results.isError && <p className="error">{describe(results.error)}</p>}
      {type.readings
        .filter((r) => r.result_kind !== 'pass_fail')
        .map((r) => (
          <ReadingChart key={r.key} r={r} items={items} byAge={bili} />
        ))}
      <section className="card">
        <h2>All results</h2>
        {items.length === 0 ? (
          <p className="muted">None yet.</p>
        ) : (
          <ul className="entries">
            {items.map((t) => (
              <li key={t.id}>
                <button className="entry" onClick={() => setEditing({ type: 'test_result', id: t.id, at: t.taken_at, data: t })}>
                  <span className="when">{day(t.taken_at)}</span>
                  <span className="what">
                    {t.values.map((v) => {
                      const r = type.readings.find((x) => x.key === v.reading_key)
                      return `${type.readings.length > 1 ? `${r?.label ?? v.reading_key} ` : ''}${readingValue(r, v)}`
                    }).join(', ')}
                    {bili && ` · at ${t.age_hours} h`}
                    {t.method && <span className="muted small"> · {t.method}</span>}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>
      {editing && <EditRecord entry={editing} fmt={fmt} onClose={() => setEditing(null)} />}
    </main>
  )
}

function ReadingChart({ r, items, byAge }: { r: Reading; items: TestResult[]; byAge: boolean }) {
  const pts = items
    .map((t) => ({ t, v: t.values.find((v) => v.reading_key === r.key)?.numeric_value }))
    .filter((x): x is { t: TestResult; v: number } => x.v != null)
    .map(({ t, v }) => ({ x: byAge ? t.age_hours : Date.parse(t.taken_at), y: v }))
  const lo = r.normal_low ?? undefined
  const hi = r.normal_high ?? undefined
  const band = !byAge && (lo != null || hi != null)
  const outside = band ? pts.filter((p) => (lo != null && p.y < lo) || (hi != null && p.y > hi)).length : 0
  return (
    <figure className="card chart">
      <figcaption>
        <h2>
          {r.label}
          {r.unit ? ` (${r.unit})` : ''}
        </h2>
        <p className="muted small">
          {pts.length === 0
            ? 'No values yet.'
            : band
              ? `${pts.length} values; normal range ${lo ?? '…'} to ${hi ?? '…'} (shaded)${outside ? `; ${outside} outside it` : ''}.`
              : `${pts.length} values.`}
        </p>
      </figcaption>
      <div className="chart-box">
        <ResponsiveContainer width="100%" height={200}>
          <ScatterChart>
            <CartesianGrid stroke="var(--line)" />
            <XAxis
              type="number"
              dataKey="x"
              domain={byAge ? [(min: number) => Math.max(0, min - 6), 'dataMax + 6'] : ['dataMin', 'dataMax']}
              tickFormatter={(x) => (byAge ? `${x} h` : day(new Date(Number(x)).toISOString()))}
              {...AXIS}
            />
            <YAxis type="number" dataKey="y" domain={['auto', 'auto']} width={56} {...AXIS} />
            {band && <ReferenceArea y1={lo} y2={hi} fill="var(--chart-1)" fillOpacity={0.12} ifOverflow="extendDomain" />}
            <Tooltip {...TIP} formatter={(v, n) => (n === 'x' ? (byAge ? `${v} h old` : day(new Date(Number(v)).toISOString())) : `${v}${r.unit ? ` ${r.unit}` : ''}`)} />
            <Scatter data={pts} fill="var(--chart-3)" line={{ stroke: 'var(--chart-3)' }} isAnimationActive={false} />
          </ScatterChart>
        </ResponsiveContainer>
      </div>
    </figure>
  )
}
