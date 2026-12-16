import type { components } from './api-types'
import { milkText } from './bottle'
import { describeDiaper } from './diapers'
import { length, temperature, volume, weight, type LengthUnit, type TempUnit, type VolumeUnit, type WeightUnit } from './units'

type S = components['schemas']
export type Feed = S['Feed']
export type Sleep = S['Sleep']
export type Pump = S['Pump']
export type Entry = S['Entry']
export type Deleted = S['Deleted']
export type Status = S['Status']
export type ActiveTimer = S['ActiveTimer']
export type Side = S['Side']
export type Segment = S['Segment']
export type Dose = S['Dose']
export type Temperature = S['Temperature']
export type Bath = S['Bath']
export type TempMethod = S['Method']
export type Medication = S['Medication']
export type MedStatus = S['MedStatus']
export type DoseWarning = S['Warning']
export type Measurement = S['Measurement']
export type MeasurementType = S['MeasurementType']
export type MeasurementSource = S['Source']
export type Percentiles = S['Percentiles']
export type Appointment = S['Appointment']
export type Visit = S['Visit']
export type TestType = S['TestType']
export type TestResult = S['TestResult']
export type Reading = S['Reading']
export type Document = S['Document']
export type StashAdjustment = S['Adjustment']
export type Stash = S['Stash']
export type Summary = S['Summary']
export type ChildMilestone = S['ChildMilestone']
export type RecordType = Entry['type']

export const PATHS: Record<RecordType, string> = {
  diaper: '/api/v1/diapers',
  feed: '/api/v1/feeds',
  sleep: '/api/v1/sleeps',
  pump: '/api/v1/pumps',
  dose: '/api/v1/medication-doses',
  temperature: '/api/v1/temperatures',
  bath: '/api/v1/baths',
  measurement: '/api/v1/measurements',
  appointment: '/api/v1/appointments',
  // Child-scoped: see `basePath`.
  test_result: '/api/v1/test-results',
  // Created under the child; edited, deleted and restored here.
  document: '/api/v1/documents',
  stash_adjustment: '/api/v1/milk-stash/adjustments',
}

/** Where a record lives (test results sit under their child). */
export function basePath(e: Entry | Deleted): string {
  return e.type === 'test_result' ? `/api/v1/children/${e.data.child_id}/test-results` : PATHS[e.type]
}

/** The free text shown under an entry: a note, or a visit's reason. */
export function entryNote(e: Entry | Deleted): string | null | undefined {
  return e.type === 'appointment' || e.type === 'stash_adjustment' ? e.data.reason : e.data.note
}

/** How entries are written out: the household units, and medicine names for doses. */
export type Fmt = { unit: VolumeUnit; temp: TempUnit; weight: WeightUnit; length: LengthUnit; tests: ReadonlyMap<string, TestType>; meds: ReadonlyMap<string, Pick<Medication, 'name' | 'dose_unit' | 'child_id'>> }

export const METHODS: { method: TempMethod; label: string }[] = [
  { method: 'armpit', label: 'Armpit' },
  { method: 'rectal', label: 'Rectal' },
  { method: 'ear', label: 'Ear' },
  { method: 'forehead', label: 'Forehead' },
]
const methodLabel = (m: TempMethod) => METHODS.find((x) => x.method === m)?.label ?? m

/** "2.5 ml", "1 drop", "2 drops". */
export function doseAmount(dose: number, unit: string): string {
  const n = Math.round(dose * 1000) / 1000
  return `${n} ${unit === 'drop' && n !== 1 ? 'drops' : unit}`
}

export function describeDose(d: Dose, fmt: Fmt): string {
  const m = fmt.meds.get(d.medication_id)
  return `${m?.name ?? 'Medicine'} · ${doseAmount(d.dose, m?.dose_unit ?? '')}`.trim()
}

export const MEASURES: { type: MeasurementType; label: string }[] = [
  { type: 'weight_g', label: 'Weight' },
  { type: 'length_mm', label: 'Length' },
  { type: 'head_mm', label: 'Head' },
]

/** "3.4 kg", "50.5 cm", in the household units. */
export function measureValue(type: MeasurementType, v: number, fmt: Pick<Fmt, 'weight' | 'length'>): string {
  return type === 'weight_g' ? weight(v, fmt.weight) : length(v, fmt.length)
}

export function describeMeasurement(m: Measurement, fmt: Fmt): string {
  const label = MEASURES.find((x) => x.type === m.type)!.label
  return `${label} · ${measureValue(m.type, m.value, fmt)}${m.source === 'doctor' ? ' · doctor' : ''}`
}

/** "180 µmol/L", "pass", "9": one reading's value. */
export function readingValue(r: Pick<Reading, 'result_kind' | 'unit'> | undefined, v: { numeric_value?: number | null; passed?: boolean | null }): string {
  if (v.passed != null) return v.passed ? 'pass' : 'not passed'
  const n = v.numeric_value ?? 0
  return r?.unit ? `${n} ${r.unit}` : String(n)
}

export function describeTestResult(t: TestResult, fmt: Pick<Fmt, 'tests'>): string {
  const type = fmt.tests.get(t.test_type_id)
  const vals = t.values.map((v) => {
    const r = type?.readings.find((x) => x.key === v.reading_key)
    const value = readingValue(r, v)
    return t.values.length === 1 ? value : `${r?.label ?? v.reading_key} ${value}`
  })
  return `${type?.name ?? 'Test'} · ${vals.join(', ')}${type?.key === 'bilirubin' ? ` · at ${t.age_hours} h` : ''}`
}

const DOC_KIND = { pdf: 'PDF', image: 'Photo', link: 'Link' } as const

export function describeDocument(d: Document): string {
  return `${DOC_KIND[d.kind]} · ${d.title}`
}

/** Where a document opens: its file, or its link. */
export function documentHref(d: Document): string {
  return d.kind === 'link' ? (d.url ?? '#') : `/api/v1/documents/${d.id}/file`
}

export function describeAppointment(a: Appointment): string {
  return ['Visit', a.provider].filter(Boolean).join(' · ')
}

export function describeTemperature(t: Temperature, unit: TempUnit): string {
  return `Temperature · ${temperature(t.temp_cc, unit)} · ${methodLabel(t.method)}`
}

/** "8 min", "1 h 05 min". */
export function duration(fromIso: string, toIso?: string | null, now = Date.now()): string {
  const ms = (toIso ? Date.parse(toIso) : now) - Date.parse(fromIso)
  const mins = Math.max(0, Math.round(ms / 60_000))
  if (mins < 60) return `${mins} min`
  return `${Math.floor(mins / 60)} h ${String(mins % 60).padStart(2, '0')} min`
}

/** A running timer's clock: "4:07" under an hour, "1:04:07" after. */
export function stopwatch(fromIso: string, now = Date.now()): string {
  const s = Math.max(0, Math.floor((now - Date.parse(fromIso)) / 1000))
  const p = (n: number) => String(n).padStart(2, '0')
  const h = Math.floor(s / 3600)
  return h ? `${h}:${p(Math.floor(s / 60) % 60)}:${p(s % 60)}` : `${Math.floor(s / 60)}:${p(s % 60)}`
}

export const sideLabel = (s: Side) => (s === 'left' ? 'Left' : 'Right')

/** Minutes per side, open segments counted to now. */
export function sideMinutes(segs: Segment[], now = Date.now()): { left: number; right: number } {
  const out = { left: 0, right: 0 }
  for (const s of segs) out[s.side] += ((s.ended_at ? Date.parse(s.ended_at) : now) - Date.parse(s.started_at)) / 60_000
  return { left: Math.round(out.left), right: Math.round(out.right) }
}

export function describeFeed(f: Feed, unit: VolumeUnit = 'ml'): string {
  if (f.kind === 'bottle') {
    const milk = milkText(f.breast_milk_ml ?? 0, f.formula_ml ?? 0, unit)
    const drunk = f.leftover_ml ? ` (${volume((f.amount_ml ?? 0) - f.leftover_ml, unit)} drunk)` : ''
    return `Bottle · ${milk}${drunk}`
  }
  const m = sideMinutes(f.segments)
  const sides = [m.left || f.segments.some((s) => s.side === 'left') ? `L ${m.left} min` : '', m.right || f.segments.some((s) => s.side === 'right') ? `R ${m.right} min` : '']
    .filter(Boolean)
    .join(', ')
  if (!f.ended_at) {
    const now = f.segments.findLast((s) => !s.ended_at)
    return `Breast feed · running · ${now ? sideLabel(now.side) : 'paused'}`
  }
  return `Breast feed · ${duration(f.started_at, f.ended_at)}${sides ? ` · ${sides}` : ''}`
}

export function describeSleep(s: Sleep): string {
  const what = s.kind === 'night' ? 'Night sleep' : 'Nap'
  return s.ended_at ? `${what} · ${duration(s.started_at, s.ended_at)}` : `${what} · asleep now`
}

export function describePump(p: Pump, unit: VolumeUnit = 'ml'): string {
  const amounts =
    p.total_ml != null
      ? volume(p.total_ml, unit)
      : [p.left_ml != null ? `L ${volume(p.left_ml, unit)}` : '', p.right_ml != null ? `R ${volume(p.right_ml, unit)}` : ''].filter(Boolean).join(', ')
  if (!p.ended_at) return 'Pumping · running'
  return `Pump · ${duration(p.started_at, p.ended_at)}${amounts ? ` · ${amounts}` : ''}`
}

export function describeEntry(e: Entry | Deleted, fmt: Fmt): string {
  const unit = fmt.unit
  switch (e.type) {
    case 'diaper':
      return describeDiaper(e.data)
    case 'feed':
      return describeFeed(e.data, unit)
    case 'sleep':
      return describeSleep(e.data)
    case 'pump':
      return describePump(e.data, unit)
    case 'dose':
      return describeDose(e.data, fmt)
    case 'temperature':
      return describeTemperature(e.data, fmt.temp)
    case 'bath':
      return 'Bath'
    case 'measurement':
      return describeMeasurement(e.data, fmt)
    case 'appointment':
      return describeAppointment(e.data)
    case 'test_result':
      return describeTestResult(e.data, fmt)
    case 'document':
      return describeDocument(e.data)
    case 'stash_adjustment':
      return `Milk stash ${e.data.delta_ml > 0 ? '+' : '−'}${volume(Math.abs(e.data.delta_ml), fmt.unit)}`
  }
}

/** When an entry happened: a diaper's `at`, a timer's start. */
export function entryAt(e: Entry | Deleted): string {
  switch (e.type) {
    case 'diaper':
      return e.data.at
    case 'dose':
      return e.data.given_at
    case 'temperature':
      return e.data.taken_at
    case 'bath':
      return e.data.bathed_at
    case 'measurement':
      return e.data.measured_at
    case 'appointment':
      return e.data.visited_at
    case 'test_result':
      return e.data.taken_at
    case 'document':
      return e.data.dated_at
    case 'stash_adjustment':
      return e.data.at
    default:
      return e.data.started_at
  }
}
