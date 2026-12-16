import { useQuery } from '@tanstack/react-query'
import { cloneElement, useDeferredValue, useState, type ReactNode } from 'react'
import {
  Bar,
  BarChart,
  CartesianGrid,
  ComposedChart,
  Legend,
  Line,
  ResponsiveContainer,
  Scatter,
  ScatterChart,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts'
import { api, call, describe } from '../api'
import type { components } from '../api-types'
import { useChild } from '../child'
import { useFeatures, useSettings } from '../settings'
import { average, axisHours, bucketLabel, fullBuckets, hm, localDate, rangeQuery, type RangeName } from '../trends'
import { fromMl, volume } from '../units'

type Q = { from: string; to: string; bucket: 'day' | 'week' }
type Metric = 'sleep-total' | 'sleep-longest' | 'feed-intervals' | 'feed-times' | 'intake' | 'diapers' | 'pumping'

function useMetric<M extends Metric>(childId: string | undefined, metric: M, q: Q | null, on = true) {
  return useQuery({
    queryKey: ['stats', childId, metric, q],
    enabled: on && !!childId && !!q,
    queryFn: () =>
      call(
        // One typed endpoint per metric; the paths differ only in the last part.
        api.GET(`/api/v1/children/{id}/stats/${metric}` as '/api/v1/children/{id}/stats/diapers', {
          params: { path: { id: childId! }, query: q! },
        }),
      ) as unknown as Promise<{ items: StatsItems[M][]; bucket: 'day' | 'week' }>,
    placeholderData: (prev) => prev,
  })
}

type S = components['schemas']
type StatsItems = {
  'sleep-total': S['SleepTotal']
  'sleep-longest': S['SleepLongest']
  'feed-intervals': S['FeedIntervals']
  'feed-times': S['FeedTime']
  intake: S['Intake']
  diapers: S['Diapers']
  pumping: S['Pumping']
}

const RANGES: { name: RangeName; label: string }[] = [
  { name: '7d', label: '7 days' },
  { name: '30d', label: '30 days' },
  { name: 'all', label: 'All time' },
]

const AXIS = { stroke: 'var(--muted)', fontSize: 12, tickLine: false }
const TIP = {
  contentStyle: { background: 'var(--card)', border: '1px solid var(--line)', borderRadius: 10, color: 'var(--fg)' },
  labelStyle: { color: 'var(--fg)' },
  cursor: { fill: 'color-mix(in srgb, var(--fg) 8%, transparent)' },
}

export default function Trends() {
  const { child } = useChild()
  const settings = useSettings().data
  const [range, setRange] = useState<RangeName>('7d')
  // Switching range redraws several charts; keep the buttons responsive meanwhile.
  const shown = useDeferredValue(range)
  // "Today" as of opening the page; reopening (or a range change after midnight) moves it.
  const [opened] = useState(() => new Date())
  const q = child && settings ? rangeQuery(shown, localDate(opened, settings.time_zone), localDate(new Date(child.born_at), settings.time_zone)) : null
  const unit = settings?.units.volume ?? 'ml'
  const id = child?.id

  const on = useFeatures()
  const feeds = on.breastfeeding || on.bottles
  const sleep = useMetric(id, 'sleep-total', q, on.sleep)
  const longest = useMetric(id, 'sleep-longest', q, on.sleep)
  const intervals = useMetric(id, 'feed-intervals', q, feeds)
  const times = useMetric(id, 'feed-times', q, feeds)
  const intake = useMetric(id, 'intake', q, feeds)
  const diapers = useMetric(id, 'diapers', q, on.diapers)
  const pumping = useMetric(id, 'pumping', q, on.pumping)
  const all = [sleep, longest, intervals, times, intake, diapers, pumping]
  const error = all.find((m) => m.isError)?.error
  const bucket = q?.bucket ?? 'day'
  const label = (b: string) => bucketLabel(b, bucket)
  const per = bucket === 'week' ? 'a week' : 'a day'

  if (!child) return <p className="center muted">No child yet.</p>

  const sleepRows = (sleep.data?.items ?? []).map((r) => ({ label: label(r.bucket), Nap: r.nap_minutes / 60, Night: r.night_minutes / 60 }))
  const longestRows = (longest.data?.items ?? []).map((r) => ({ label: label(r.bucket), Longest: r.minutes == null ? null : r.minutes / 60 }))
  const intervalRows = (intervals.data?.items ?? []).map((r) => ({
    label: label(r.bucket),
    Average: r.average_minutes == null ? null : r.average_minutes / 60,
    Longest: r.longest_minutes == null ? null : r.longest_minutes / 60,
  }))
  const intakeRows = (intake.data?.items ?? []).map((r) => ({
    label: label(r.bucket),
    'Breast milk': fromMl(r.breast_milk_ml, unit),
    Formula: fromMl(r.formula_ml, unit),
    'At the breast (min)': r.breast_minutes,
    'Guide (2.5 oz/lb)': r.target_ml == null ? null : fromMl(r.target_ml, unit),
  }))
  const diaperRows = (diapers.data?.items ?? []).map((r) => ({ label: label(r.bucket), Wet: r.wet, Dirty: r.dirty }))
  const pumpItems = pumping.data?.items ?? []
  const pumpRows = pumpItems.map((r) => ({
    label: label(r.bucket),
    Left: fromMl(r.left_ml, unit),
    Right: fromMl(r.right_ml, unit),
    'Not split': fromMl(r.unsplit_ml, unit),
    Sessions: r.sessions,
  }))
  const stashRows = pumpItems.map((r) => ({ label: label(r.bucket), Stash: fromMl(r.stash_ml, unit) }))
  const days = [...new Set((times.data?.items ?? []).map((f) => f.day))]
  const timeRows = (times.data?.items ?? []).map((f) => ({ x: days.indexOf(f.day), y: f.minute / 60, kind: f.kind }))

  // Averages leave out today and part-weeks, which would read low.
  const whole = <T extends { bucket: string }>(items: T[] | undefined) => (q ? fullBuckets(items ?? [], q, q.to) : (items ?? []))
  const sleepAvg = average(whole(sleep.data?.items).map((r) => r.nap_minutes + r.night_minutes))
  const longestMax = Math.max(0, ...(longest.data?.items ?? []).map((r) => r.minutes ?? 0))
  const gaps = whole(intervals.data?.items).filter((r) => r.average_minutes != null)
  const gapAvg = average(gaps.map((r) => r.average_minutes!))
  const drunk = average(whole(intake.data?.items).map((r) => r.breast_milk_ml + r.formula_ml))
  const targets = whole(intake.data?.items).filter((r) => r.target_ml != null)
  const target = targets.length ? average(targets.map((r) => r.target_ml!)) : null
  const pumpedAvg = average(whole(pumpItems).map((r) => r.left_ml + r.right_ml + r.unsplit_ml))
  const sessionsAvg = average(whole(pumpItems).map((r) => r.sessions))
  const stashNow = pumpItems.at(-1)?.stash_ml
  const diaperAvg = average(whole(diapers.data?.items).map((r) => r.total))

  return (
    <main className="page trends">
      <h1>Trends</h1>
      <div className="segmented" role="group" aria-label="Range">
        {RANGES.map((r) => (
          <button key={r.name} aria-pressed={range === r.name} className={range === r.name ? 'on' : ''} onClick={() => setRange(r.name)}>
            {r.label}
          </button>
        ))}
      </div>
      {error && <p className="error">{describe(error)}</p>}

      {on.sleep && (
        <>
          <Chart title="Sleep" summary={sleep.data && `Average ${hm(sleepAvg)} ${per}.`}>
            <BarChart data={sleepRows}>
              <CartesianGrid vertical={false} stroke="var(--line)" />
              <XAxis dataKey="label" {...AXIS} />
              <YAxis {...AXIS} tickFormatter={axisHours} width={48} />
              <Tooltip {...TIP} formatter={(v) => hm(Number(v) * 60)} />
              <Legend />
              <Bar dataKey="Night" stackId="s" fill="var(--chart-1)" isAnimationActive={false} />
              <Bar dataKey="Nap" stackId="s" fill="var(--chart-2)" isAnimationActive={false} radius={[4, 4, 0, 0]} />
            </BarChart>
          </Chart>

          <Chart title="Longest sleep" summary={longest.data && (longestMax ? `Longest: ${hm(longestMax)}.` : 'No finished sleeps yet.')}>
            <BarChart data={longestRows}>
              <CartesianGrid vertical={false} stroke="var(--line)" />
              <XAxis dataKey="label" {...AXIS} />
              <YAxis {...AXIS} tickFormatter={axisHours} width={48} />
              <Tooltip {...TIP} formatter={(v) => hm(Number(v) * 60)} />
              <Bar dataKey="Longest" fill="var(--chart-1)" isAnimationActive={false} radius={[4, 4, 0, 0]} />
            </BarChart>
          </Chart>
        </>
      )}

      {feeds && (
        <>
          <Chart title="Feed times" summary={times.data && `${times.data.items.length} feeds.`}>
            <ScatterChart>
              <CartesianGrid stroke="var(--line)" />
              <XAxis
                type="number"
                dataKey="x"
                domain={[-0.5, Math.max(days.length - 0.5, 0.5)]}
                ticks={days.map((_, i) => i)}
                tickFormatter={(i) => (days[i] ? bucketLabel(days[i], 'day') : '')}
                {...AXIS}
              />
              <YAxis type="number" dataKey="y" domain={[0, 24]} ticks={[0, 6, 12, 18, 24]} reversed tickFormatter={(h) => `${String(h).padStart(2, '0')}:00`} width={52} {...AXIS} />
              <Tooltip
                {...TIP}
                formatter={(v, n) =>
                  n === 'y'
                    ? [`${Math.floor(Number(v))}:${String(Math.round((Number(v) % 1) * 60)).padStart(2, '0')}`, 'Time']
                    : [days[Number(v)] ? bucketLabel(days[Number(v)], 'day') : '', 'Day']
                }
              />
              <Legend />
              <Scatter name="Breast" data={timeRows.filter((r) => r.kind === 'breast')} fill="var(--chart-1)" isAnimationActive={false} />
              <Scatter name="Bottle" data={timeRows.filter((r) => r.kind === 'bottle')} fill="var(--chart-3)" isAnimationActive={false} />
            </ScatterChart>
          </Chart>

          <Chart title="Time between feeds" summary={intervals.data && (gaps.length ? `Average ${hm(gapAvg)}.` : 'Not enough feeds yet.')}>
            <ComposedChart data={intervalRows}>
              <CartesianGrid vertical={false} stroke="var(--line)" />
              <XAxis dataKey="label" {...AXIS} />
              <YAxis {...AXIS} tickFormatter={axisHours} width={48} />
              <Tooltip {...TIP} formatter={(v) => (v == null ? '–' : hm(Number(v) * 60))} />
              <Legend />
              <Bar dataKey="Average" fill="var(--chart-1)" isAnimationActive={false} radius={[4, 4, 0, 0]} />
              <Line dataKey="Longest" stroke="var(--chart-3)" strokeWidth={2} dot isAnimationActive={false} connectNulls />
            </ComposedChart>
          </Chart>

          <Chart
            title="Intake"
            summary={
              intake.data &&
              `Bottles: ${volume(Math.round(drunk), unit)} drunk ${per} on average.` +
                (target == null
                  ? ' Add a weight on the Health page to see the feeding guide.'
                  : ` Guide: ${volume(Math.round(target), unit)} ${per} (2.5 oz per lb of weight, at most 32 oz a day; projected along the weight percentile after the last weigh-in).`)
            }
          >
            <ComposedChart data={intakeRows}>
              <CartesianGrid vertical={false} stroke="var(--line)" />
              <XAxis dataKey="label" {...AXIS} />
              <YAxis yAxisId="v" {...AXIS} unit={` ${unit}`} width={56} />
              {on.breastfeeding && <YAxis yAxisId="m" orientation="right" {...AXIS} unit=" min" width={52} />}
              <Tooltip {...TIP} />
              <Legend />
              <Bar yAxisId="v" dataKey="Breast milk" stackId="i" fill="var(--chart-1)" isAnimationActive={false} />
              <Bar yAxisId="v" dataKey="Formula" stackId="i" fill="var(--chart-2)" isAnimationActive={false} radius={[4, 4, 0, 0]} />
              {on.breastfeeding && <Line yAxisId="m" dataKey="At the breast (min)" stroke="var(--chart-3)" strokeWidth={2} dot isAnimationActive={false} />}
              <Line yAxisId="v" dataKey="Guide (2.5 oz/lb)" stroke="var(--fg)" strokeOpacity={0.7} strokeWidth={2} strokeDasharray="6 4" dot={false} isAnimationActive={false} connectNulls />
            </ComposedChart>
          </Chart>
        </>
      )}

      {on.diapers && (
        <Chart title="Diapers" summary={diapers.data && `Average ${Math.round(diaperAvg * 10) / 10} ${per}.`}>
          <BarChart data={diaperRows}>
            <CartesianGrid vertical={false} stroke="var(--line)" />
            <XAxis dataKey="label" {...AXIS} />
            <YAxis {...AXIS} allowDecimals={false} width={32} />
            <Tooltip {...TIP} />
            <Legend />
            <Bar dataKey="Wet" fill="var(--chart-1)" isAnimationActive={false} radius={[4, 4, 0, 0]} />
            <Bar dataKey="Dirty" fill="var(--chart-2)" isAnimationActive={false} radius={[4, 4, 0, 0]} />
          </BarChart>
        </Chart>
      )}

      {on.pumping && (
        <>
          <Chart
            title="Pumping"
            summary={pumping.data && `Average ${volume(Math.round(pumpedAvg), unit)} in ${Math.round(sessionsAvg * 10) / 10} sessions ${per}, for the household.`}
          >
            <ComposedChart data={pumpRows}>
              <CartesianGrid vertical={false} stroke="var(--line)" />
              <XAxis dataKey="label" {...AXIS} />
              <YAxis yAxisId="v" {...AXIS} unit={` ${unit}`} width={56} />
              <YAxis yAxisId="n" orientation="right" {...AXIS} allowDecimals={false} width={32} />
              <Tooltip {...TIP} />
              <Legend />
              <Bar yAxisId="v" dataKey="Left" stackId="p" fill="var(--chart-1)" isAnimationActive={false} />
              <Bar yAxisId="v" dataKey="Right" stackId="p" fill="var(--chart-2)" isAnimationActive={false} />
              <Bar yAxisId="v" dataKey="Not split" stackId="p" fill="color-mix(in srgb, var(--chart-1) 45%, var(--chart-2))" isAnimationActive={false} radius={[4, 4, 0, 0]} />
              <Line yAxisId="n" dataKey="Sessions" stroke="var(--chart-3)" strokeWidth={2} dot isAnimationActive={false} />
            </ComposedChart>
          </Chart>

          {on.milk_stash && (
            <Chart title="Milk stash" summary={stashNow != null && `${volume(stashNow, unit)} at the end of the range: pumped milk less breast-milk bottles and adjustments.`}>
              <ComposedChart data={stashRows}>
                <CartesianGrid vertical={false} stroke="var(--line)" />
                <XAxis dataKey="label" {...AXIS} />
                <YAxis {...AXIS} unit={` ${unit}`} width={56} />
                <Tooltip {...TIP} />
                <Line dataKey="Stash" stroke="var(--chart-1)" strokeWidth={2} dot isAnimationActive={false} />
              </ComposedChart>
            </Chart>
          )}
        </>
      )}
    </main>
  )
}

/** A chart with a heading and a one-line summary; Recharts adds keyboard access to the values. */
function Chart({ title, summary, children }: { title: string; summary: ReactNode; children: React.ReactElement }) {
  return (
    <figure className="card chart">
      <figcaption>
        <h2>{title}</h2>
        <p className="muted small">{summary || '…'}</p>
      </figcaption>
      <div className="chart-box">
        <ResponsiveContainer width="100%" height={220}>
          {/* The SVG's name and description, for screen readers. */}
          {cloneElement(children as React.ReactElement<{ title?: string; desc?: string }>, { title, desc: typeof summary === 'string' ? summary : undefined })}
        </ResponsiveContainer>
      </div>
    </figure>
  )
}
