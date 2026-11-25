import { useEffect, useState } from 'react'
import { useSettings } from './settings'

/** "HH:MM" of `at` in time zone `tz`. */
export function clockIn(at: Date, tz: string): string {
  const parts = new Intl.DateTimeFormat('en-GB', { timeZone: tz, hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).formatToParts(at)
  const get = (t: string) => parts.find((p) => p.type === t)?.value ?? '00'
  return `${get('hour')}:${get('minute')}`
}

/** Same rule as the server's: [start, end), crossing midnight when start > end; equal is empty. */
export function inWindow(hhmm: string, start: string, end: string): boolean {
  if (start === end) return false
  return start < end ? hhmm >= start && hhmm < end : hhmm >= start || hhmm < end
}

export type NightPref = 'auto' | 'on' | 'off'
const KEY = 'night-palette'

export function readPref(): NightPref {
  try {
    const v = localStorage.getItem(KEY)
    return v === 'on' || v === 'off' ? v : 'auto'
  } catch {
    return 'auto'
  }
}

export function writePref(p: NightPref) {
  try {
    if (p === 'auto') localStorage.removeItem(KEY)
    else localStorage.setItem(KEY, p)
  } catch {
    /* private mode: it just won't stick */
  }
  window.dispatchEvent(new Event('night-pref'))
}

/** The browser bar at night (Moss); by day each theme-color meta keeps its own (dark or light). */
const NIGHT_BAR = '#0a0b06'

/** Applies the night palette (`<html data-night>`) and keeps it current. */
export function useNightPalette() {
  const settings = useSettings().data
  const [pref, setPref] = useState(readPref)
  const [now, setNow] = useState(() => new Date())
  useEffect(() => {
    const t = setInterval(() => setNow(new Date()), 60_000)
    const p = () => setPref(readPref())
    window.addEventListener('night-pref', p)
    return () => {
      clearInterval(t)
      window.removeEventListener('night-pref', p)
    }
  }, [])
  const night =
    pref === 'on' ||
    (pref === 'auto' && !!settings && inWindow(clockIn(now, settings.time_zone), settings.night_start, settings.night_end))
  useEffect(() => {
    const root = document.documentElement
    if (night) root.dataset.night = ''
    else delete root.dataset.night
    for (const m of Array.from(document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]'))) {
      m.dataset.day ??= m.content
      m.content = night ? NIGHT_BAR : m.dataset.day
    }
  }, [night])
  return night
}
