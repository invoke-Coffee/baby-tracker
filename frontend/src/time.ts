/** "just now", "5 min", "1 h 20 min", "2 d 3 h". */
export function since(iso: string, now = Date.now()): string {
  const mins = Math.max(0, Math.floor((now - Date.parse(iso)) / 60_000))
  if (mins < 1) return 'just now'
  if (mins < 60) return `${mins} min`
  const h = Math.floor(mins / 60)
  if (h < 24) return mins % 60 ? `${h} h ${mins % 60} min` : `${h} h`
  const d = Math.floor(h / 24)
  return h % 24 ? `${d} d ${h % 24} h` : `${d} d`
}

/** "5 min ago", or "just now". */
export function ago(iso: string, now = Date.now()): string {
  const s = since(iso, now)
  return s === 'just now' ? s : `${s} ago`
}

/** The time of day, in `tz` (the household's zone) when given, else the phone's. */
export function clock(iso: string, tz?: string): string {
  return new Date(iso).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit', timeZone: tz })
}

/** The calendar day (`YYYY-MM-DD`) in `tz` when given, else the phone's zone. */
export function dayKey(iso: string, tz?: string): string {
  return new Intl.DateTimeFormat('en-CA', { timeZone: tz, year: 'numeric', month: '2-digit', day: '2-digit' }).format(new Date(iso))
}

/** "Today", "Yesterday", "Mon 24 Nov", by the day in `tz` (or the phone's zone). */
export function dayLabel(iso: string, now = new Date(), tz?: string): string {
  const key = dayKey(iso, tz)
  const today = dayKey(now.toISOString(), tz)
  if (key === today) return 'Today'
  const [y, m, d] = today.split('-').map(Number)
  if (key === new Date(Date.UTC(y, m - 1, d - 1)).toISOString().slice(0, 10)) return 'Yesterday'
  return new Date(iso).toLocaleDateString([], { weekday: 'short', day: 'numeric', month: 'short', timeZone: tz })
}

/** For <input type="datetime-local">, in local time. */
export function toLocalInput(iso: string): string {
  const d = new Date(iso)
  const p = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`
}

export function fromLocalInput(v: string): string {
  return new Date(v).toISOString()
}

/** The local calendar date, for <input type="date">. */
export function localDate(iso: string): string {
  return toLocalInput(iso).slice(0, 10)
}

/** Minutes since local midnight. */
export function minuteOfDay(iso: string): number {
  const d = new Date(iso)
  return d.getHours() * 60 + d.getMinutes()
}

/** A local date ("2026-11-25") at a minute of that day, as ISO. */
export function atMinute(date: string, minute: number): string {
  const [y, m, d] = date.split('-').map(Number)
  return new Date(y, m - 1, d, Math.floor(minute / 60), minute % 60).toISOString()
}

/**
 * Times to pick from, every `step` minutes through the day. `keep` (a minute
 * of the day) is added in order when it falls between steps, so a time that
 * was logged exactly isn't lost by opening the picker.
 */
export function stepMinutes(step = 15, keep?: number): number[] {
  const out: number[] = []
  for (let m = 0; m < 24 * 60; m += step) out.push(m)
  if (keep !== undefined && keep % step !== 0) out.splice(Math.floor(keep / step) + 1, 0, keep)
  return out
}

/** "2:15 PM" (or the locale's form) for a minute of the day. */
export function minuteLabel(minute: number): string {
  return new Date(2000, 0, 1, Math.floor(minute / 60), minute % 60).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })
}
