import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { CartesianGrid, ComposedChart, Line, ResponsiveContainer, Scatter, ScatterChart, Tooltip, XAxis, YAxis } from 'recharts'
import { useActions } from '../actions'
import { api, call, describe } from '../api'
import { useChild } from '../child'
import { MeasurementSheet } from '../components/MeasurementSheet'
import { ageLabel, ageTicks, chartUnit, percentileText } from '../growth'
import { MEASURES, measureValue, type Percentiles } from '../records'
import { useFmt, useSettings } from '../settings'
import { addDays, localDate } from '../trends'
import { fromCc, temperature } from '../units'

const AXIS = { stroke: 'var(--muted)', fontSize: 12, tickLine: false }
const TIP = {
  contentStyle: { background: 'var(--card)', border: '1px solid var(--line)', borderRadius: 10, color: 'var(--fg)' },
  labelStyle: { color: 'var(--fg)' },
}
const BANDS = [
  { key: 'p97', label: '97th', dash: '4 4' },
  { key: 'p85', label: '85th', dash: '2 4' },
  { key: 'p50', label: '50th', dash: undefined },
  { key: 'p15', label: '15th', dash: '2 4' },
  { key: 'p3', label: '3rd', dash: '4 4' },
] as const

export default function Health() {
  const { child } = useChild()
  const fmt = useFmt(child?.id)
  const settings = useSettings().data
  const actions = useActions(child?.id, fmt.unit, fmt.temp)
  const [adding, setAdding] = useState<null | 'now' | 'birth'>(null)
  const pct = useQuery({
    queryKey: ['percentiles', child?.id],
    enabled: !!child,
    queryFn: () => call(api.GET('/api/v1/measurements/percentiles', { params: { query: { child_id: child!.id } } })),
  })
  // Temperatures: the last 30 days.
  const [opened] = useState(() => new Date())
  const today = settings ? localDate(opened, settings.time_zone) : null
  const temps = useQuery({
    queryKey: ['stats', child?.id, 'temperature', today],
    enabled: !!child && !!today,
    queryFn: () =>
      call(api.GET('/api/v1/children/{id}/stats/temperature', { params: { path: { id: child!.id }, query: { from: addDays(today!, -29), to: today! } } })),
  })

  if (!child) return <p className="center muted">No child yet.</p>
  const p = pct.data
  const none = p && p.series.every((s) => s.points.length === 0)
  const weeksEarly = p ? Math.round(p.correction_days / 7) : 0
  const tRows = (temps.data?.items ?? []).map((t) => ({ x: Date.parse(t.taken_at), y: fromCc(t.temp_cc, fmt.temp) }))
  const tMax = Math.max(0, ...(temps.data?.items ?? []).map((t) => t.temp_cc))
  const tSpan = tRows.length ? tRows.at(-1)!.x - tRows[0].x : 0
  const tTick = (ms: number) =>
    tSpan < 36 * 3600_000 ? new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) : new Date(ms).toLocaleDateString([], { month: 'short', day: 'numeric' })

  return (
    <main className="page health">
      <div className="row-between">
        <h1>Health</h1>
        <button onClick={() => setAdding('now')}>Add measurements</button>
      </div>
      {pct.isError && <p className="error">{describe(pct.error)}</p>}
      <h2 className="section">Growth</h2>
      {p?.corrected && (
        <p className="notice small">
          {child.name} was born {weeksEarly} weeks early, so ages on these charts are corrected: moved back {weeksEarly} weeks until 24 months.
        </p>
      )}
      {none && (
        <div className="card">
          <p>No measurements yet. Start with the ones from the birth.</p>
          <button className="primary" onClick={() => setAdding('birth')}>
            Add birth measurements
          </button>
        </div>
      )}
      {p && p.series.map((s) => <GrowthChart key={s.type} s={s} corrected={p.corrected} fmt={fmt} />)}

      <h2 className="section">Temperature</h2>
      <figure className="card chart">
        <figcaption>
          <h2>Temperature, last 30 days</h2>
          <p className="muted small">
            {temps.data ? (tRows.length ? `${tRows.length} readings; highest ${temperature(tMax, fmt.temp)}.` : 'No temperatures in the last 30 days.') : '…'}
          </p>
        </figcaption>
        <div className="chart-box">
          <ResponsiveContainer width="100%" height={200}>
            <ScatterChart>
              <CartesianGrid stroke="var(--line)" />
              <XAxis type="number" dataKey="x" domain={['dataMin', 'dataMax']} tickFormatter={tTick} {...AXIS} />
              <YAxis type="number" dataKey="y" domain={['auto', 'auto']} unit={fmt.temp === 'f' ? ' °F' : ' °C'} width={64} {...AXIS} />
              <Tooltip {...TIP} formatter={(v, n) => (n === 'x' ? new Date(Number(v)).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' }) : `${Number(v).toFixed(1)}°`)} />
              <Scatter name="Temperature" data={tRows} fill="var(--chart-2)" line={{ stroke: 'var(--chart-2)' }} isAnimationActive={false} />
            </ScatterChart>
          </ResponsiveContainer>
        </div>
      </figure>

      <MeasurementSheet
        open={adding !== null}
        onClose={() => setAdding(null)}
        title={adding === 'birth' ? 'Birth measurements' : 'Add measurements'}
        initial={adding === 'birth' ? { measured_at: child.born_at, source: 'doctor' } : undefined}
        weightUnit={fmt.weight}
        lengthUnit={fmt.length}
        onSave={(m) => void actions.measurements(m.values, { measured_at: m.measured_at, source: m.source, note: m.note })}
      />
    </main>
  )
}

function GrowthChart({ s, corrected, fmt }: { s: Percentiles['series'][number]; corrected: boolean; fmt: ReturnType<typeof useFmt> }) {
  const label = MEASURES.find((m) => m.type === s.type)!.label
  const u = chartUnit(s.type, fmt.weight, fmt.length)
  const max = s.bands.at(-1)?.age_days ?? 183
  const bands = s.bands.map((b) => ({ age: b.age_days, p3: u.from(b.p3), p15: u.from(b.p15), p50: u.from(b.p50), p85: u.from(b.p85), p97: u.from(b.p97) }))
  const pts = s.points.filter((x) => x.reading_age_days >= 0 && x.reading_age_days <= max)
  const dot = (src: 'doctor' | 'home') => pts.filter((x) => x.source === src).map((x) => ({ age: x.reading_age_days, y: u.from(x.value), raw: x.value, pct: x.percentile }))
  const latest = s.points.at(-1)
  const summary = latest
    ? `Latest ${measureValue(s.type, latest.value, fmt)} on ${new Date(latest.measured_at).toLocaleDateString([], { month: 'short', day: 'numeric' })}: ${percentileText(latest.percentile)}.`
    : 'Nothing measured yet.'
  return (
    <figure className="card chart">
      <figcaption>
        <h2>{label}</h2>
        <p className="muted small">{summary}</p>
      </figcaption>
      <div className="chart-box">
        <ResponsiveContainer width="100%" height={240}>
          <ComposedChart data={bands}>
            <CartesianGrid stroke="var(--line)" />
            <XAxis
              type="number"
              dataKey="age"
              domain={[0, max]}
              ticks={ageTicks(max)}
              tickFormatter={(d) => ageLabel(d, max)}
              {...AXIS}
              label={corrected ? { value: 'corrected age', position: 'insideBottomRight', offset: -2, fill: 'var(--muted)', fontSize: 11 } : undefined}
            />
            <YAxis type="number" domain={['auto', 'auto']} unit={` ${u.unit}`} width={60} {...AXIS} />
            <Tooltip
              {...TIP}
              labelFormatter={(d) => `${corrected ? 'Corrected age' : 'Age'} ${ageLabel(Number(d), max)}`}
              formatter={(v, n, item) => {
                const raw = (item?.payload as { raw?: number } | undefined)?.raw
                return raw != null ? [`${measureValue(s.type, raw, fmt)} (${percentileText((item!.payload as { pct: number | null }).pct)})`, n] : [`${Number(v).toFixed(1)} ${u.unit}`, n]
              }}
            />
            {BANDS.map((b) => (
              <Line key={b.key} dataKey={b.key} name={b.label} stroke={b.key === 'p50' ? 'var(--chart-1)' : 'var(--muted)'} strokeDasharray={b.dash} dot={false} strokeWidth={b.key === 'p50' ? 2 : 1} isAnimationActive={false} legendType="none" />
            ))}
            <Scatter name="Doctor" data={dot('doctor')} dataKey="y" fill="var(--chart-3)" isAnimationActive={false} />
            <Scatter name="At home" data={dot('home')} dataKey="y" fill="var(--card)" stroke="var(--chart-3)" strokeWidth={2} isAnimationActive={false} />
          </ComposedChart>
        </ResponsiveContainer>
      </div>
      <p className="legend muted small">
        <span className="key">
          <svg width="12" height="12" aria-hidden>
            <circle cx="6" cy="6" r="5" fill="var(--chart-3)" />
          </svg>
          Doctor
        </span>
        <span className="key">
          <svg width="12" height="12" aria-hidden>
            <circle cx="6" cy="6" r="4.5" fill="none" stroke="var(--chart-3)" strokeWidth="2" />
          </svg>
          At home
        </span>
        <span>Lines: the 3rd, 15th, 50th (solid), 85th and 97th WHO percentiles.</span>
      </p>
    </figure>
  )
}
