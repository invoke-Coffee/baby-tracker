import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { Link } from 'react-router'
import { api, call, describe } from '../api'
import { useChild } from '../child'
import { MEASURES, measureValue, type Summary } from '../records'
import { useFmt } from '../settings'
import { temperature, volume } from '../units'

const HOURS = [24, 48, 72] as const
const t = (iso: string) => new Date(iso).toLocaleString([], { weekday: 'short', hour: 'numeric', minute: '2-digit' })
const hm = (mins: number) => (mins < 60 ? `${mins} min` : `${Math.floor(mins / 60)} h ${String(mins % 60).padStart(2, '0')} min`)

type Dose = Summary['doses'][number]
type Temp = Summary['temperatures'][number]

/** Doses grouped by medicine, in the order first given: one line each keeps the page to one sheet. */
function byMedicine(doses: Dose[]): [string, Dose[]][] {
  const m = new Map<string, Dose[]>()
  for (const d of doses) m.set(d.medication, [...(m.get(d.medication) ?? []), d])
  return [...m]
}

const hottest = (ts: Temp[]) => ts.reduce((a, b) => (b.temp_cc > a.temp_cc ? b : a))

/** The last 24 to 72 hours on one printable page, to bring to an appointment. */
export default function SummaryPage() {
  const { child } = useChild()
  const fmt = useFmt(child?.id)
  const [hours, setHours] = useState<(typeof HOURS)[number]>(48)
  const q = useQuery({
    queryKey: ['summary', child?.id, hours],
    enabled: !!child,
    queryFn: () => call(api.GET('/api/v1/children/{id}/summary', { params: { path: { id: child!.id }, query: { hours } } })),
  })
  const s = q.data
  const per = (n: number) => (hours === 24 ? '' : ` (${Math.round((n / hours) * 24 * 10) / 10} a day)`)
  return (
    <main className="page summary">
      <div className="no-print">
        <Link to="/health" className="back">
          ← Health
        </Link>
        <fieldset className="chips" aria-label="Period">
          {HOURS.map((h) => (
            <label key={h} className={hours === h ? 'chip on' : 'chip'}>
              <input type="radio" name="hours" checked={hours === h} onChange={() => setHours(h)} />
              {h} hours
            </label>
          ))}
        </fieldset>
        <button className="primary" onClick={() => window.print()}>
          Print
        </button>
      </div>
      {q.isError && <p className="error">{describe(q.error)}</p>}
      {s && (
        <article>
          <h1>
            {s.child_name}: the last {s.hours} hours
          </h1>
          <p className="muted">
            {new Date(s.from).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' })} to {new Date(s.to).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' })}
            {' · '}born {new Date(s.born_at).toLocaleDateString([], { dateStyle: 'medium' })}
          </p>
          <div className="summary-grid">
            <section>
              <h2>Feeds</h2>
              <ul>
                <li>
                  Breast: {s.feeds.breast_count}
                  {per(s.feeds.breast_count)}, {hm(Number(s.feeds.breast_minutes))} in all
                </li>
                <li>
                  Bottles: {s.feeds.bottle_count}, {volume(Number(s.feeds.bottle_drunk_ml), fmt.unit)} drunk
                  {Number(s.feeds.bottle_drunk_ml) > 0 &&
                    ` (breast milk ${volume(Number(s.feeds.breast_milk_drunk_ml), fmt.unit)}, formula ${volume(Number(s.feeds.formula_drunk_ml), fmt.unit)})`}
                </li>
                {s.feeds.longest_gap_minutes != null && <li>Longest gap between feeds: {hm(Number(s.feeds.longest_gap_minutes))}</li>}
              </ul>
            </section>
            <section>
              <h2>Diapers</h2>
              <ul>
                <li>
                  Wet: {s.diapers.wet}
                  {per(Number(s.diapers.wet))}
                </li>
                <li>
                  Dirty: {s.diapers.dirty}
                  {per(Number(s.diapers.dirty))}
                </li>
                {s.diapers.warning_colors.length > 0 && <li className="warn">Stool colour logged: {s.diapers.warning_colors.join(', ')}</li>}
              </ul>
            </section>
            <section>
              <h2>Sleep</h2>
              <ul>
                <li>
                  {hm(Number(s.sleep.total_minutes))} in {s.sleep.count} sleeps
                </li>
                {s.sleep.longest_minutes != null && <li>Longest: {hm(Number(s.sleep.longest_minutes))}</li>}
              </ul>
            </section>
            <section>
              <h2>Growth (latest)</h2>
              <ul>
                {MEASURES.map((m) => {
                  const x = s.latest_measurements.find((y) => y.type === m.type)
                  return (
                    <li key={m.type}>
                      {m.label}: {x ? `${measureValue(x.type, x.value, fmt)} on ${new Date(x.measured_at).toLocaleDateString([], { dateStyle: 'medium' })}` : 'not measured'}
                    </li>
                  )
                })}
              </ul>
            </section>
            <section>
              <h2>Medicines</h2>
              {s.doses.length === 0 ? (
                <p>None given.</p>
              ) : (
                <ul>
                  {byMedicine(s.doses).map(([name, ds]) => (
                    <li key={name}>
                      {name} {ds[0].dose} {ds[0].dose_unit} × {ds.length}: {ds.map((d) => t(d.given_at)).join(', ')}
                    </li>
                  ))}
                </ul>
              )}
            </section>
            <section>
              <h2>Temperatures</h2>
              {s.temperatures.length === 0 ? (
                <p>None taken.</p>
              ) : (
                <ul>
                  <li>
                    Highest {temperature(hottest(s.temperatures).temp_cc, fmt.temp)} ({t(hottest(s.temperatures).taken_at)}, {hottest(s.temperatures).method})
                  </li>
                  <li>
                    {s.temperatures.length} readings: {s.temperatures.map((x) => `${temperature(x.temp_cc, fmt.temp)} ${t(x.taken_at)}`).join(' · ')}
                  </li>
                </ul>
              )}
            </section>
          </div>
          <p className="muted small">From the baby tracker. Times are as logged at home.</p>
        </article>
      )}
    </main>
  )
}
