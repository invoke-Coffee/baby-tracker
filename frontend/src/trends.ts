/** Local calendar date `YYYY-MM-DD` of `at` in time zone `tz`. */
export function localDate(at: Date, tz: string): string {
  return new Intl.DateTimeFormat('en-CA', { timeZone: tz, year: 'numeric', month: '2-digit', day: '2-digit' }).format(at)
}

/** `YYYY-MM-DD` plus `n` days (calendar arithmetic, no time zones involved). */
export function addDays(date: string, n: number): string {
  const [y, m, d] = date.split('-').map(Number)
  return new Date(Date.UTC(y, m - 1, d + n)).toISOString().slice(0, 10)
}

export function daysBetween(from: string, to: string): number {
  const t = (s: string) => Date.UTC(+s.slice(0, 4), +s.slice(5, 7) - 1, +s.slice(8, 10))
  return Math.round((t(to) - t(from)) / 86_400_000)
}

export type RangeName = '7d' | '30d' | 'all'

/** The query for a range: up to `today`, weekly buckets past 60 days. */
export function rangeQuery(name: RangeName, today: string, born: string): { from: string; to: string; bucket: 'day' | 'week' } {
  const from = name === '7d' ? addDays(today, -6) : name === '30d' ? addDays(today, -29) : born
  const start = from < born ? born : from
  // The server takes up to two years at a time.
  const clipped = daysBetween(start, today) > 730 ? addDays(today, -730) : start
  return { from: clipped, to: today, bucket: daysBetween(clipped, today) > 60 ? 'week' : 'day' }
}

/** "13 h 20 min", "45 min". */
export function hm(minutes: number): string {
  const m = Math.round(minutes)
  if (m < 60) return `${m} min`
  return m % 60 ? `${Math.floor(m / 60)} h ${m % 60} min` : `${m / 60} h`
}

/** "Mon 24" for a day bucket, "w/c 23 Nov" for a week. */
export function bucketLabel(date: string, bucket: 'day' | 'week'): string {
  const d = new Date(`${date}T12:00:00Z`)
  return bucket === 'week'
    ? `w/c ${d.toLocaleDateString([], { day: 'numeric', month: 'short', timeZone: 'UTC' })}`
    : d.toLocaleDateString([], { weekday: 'short', day: 'numeric', timeZone: 'UTC' })
}

/**
 * The buckets wholly inside the range: not today (still going), not a week
 * that started before `from` or hasn't ended. All of them if none is whole.
 */
export function fullBuckets<T extends { bucket: string }>(items: T[], q: { from: string; bucket: 'day' | 'week' }, today: string): T[] {
  const whole = items.filter((r) =>
    q.bucket === 'day' ? r.bucket.slice(0, 10) < today : r.bucket.slice(0, 10) >= q.from && addDays(r.bucket.slice(0, 10), 6) < today,
  )
  return whole.length ? whole : items
}

export const average = (xs: number[]) => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : 0)

/** Short axis label for hours: "45m", "2h", "1h30". */
export function axisHours(hours: number): string {
  const m = Math.round(hours * 60)
  if (m < 60) return `${m}m`
  return m % 60 ? `${Math.floor(m / 60)}h${String(m % 60).padStart(2, '0')}` : `${m / 60}h`
}
