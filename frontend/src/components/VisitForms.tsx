import { useState } from 'react'
import type { Appointment, TestResult, TestType } from '../records'
import { Note, When } from './Fields'

export type AppointmentFields = { visited_at: string; provider: string; reason: string; notes: string }

export function AppointmentForm({
  initial,
  submitLabel,
  busy,
  onSubmit,
}: {
  initial?: Appointment
  submitLabel: string
  busy?: boolean
  onSubmit: (f: AppointmentFields) => void
}) {
  const [f, setF] = useState<AppointmentFields>(() => ({
    visited_at: initial?.visited_at ?? new Date().toISOString(),
    provider: initial?.provider ?? '',
    reason: initial?.reason ?? '',
    notes: initial?.notes ?? '',
  }))
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        onSubmit(f)
      }}
    >
      <When label="When" value={f.visited_at} onChange={(v) => setF({ ...f, visited_at: v })} />
      <label>
        Doctor or clinic
        <input maxLength={200} value={f.provider} onChange={(e) => setF({ ...f, provider: e.target.value })} />
      </label>
      <label>
        Reason
        <input maxLength={200} value={f.reason} onChange={(e) => setF({ ...f, reason: e.target.value })} />
      </label>
      <label>
        Notes
        <textarea maxLength={10000} rows={5} value={f.notes} onChange={(e) => setF({ ...f, notes: e.target.value })} />
      </label>
      <button type="submit" className="primary" disabled={busy}>
        {submitLabel}
      </button>
    </form>
  )
}

export type ResultFields = {
  test_type_id: string
  taken_at: string
  method: string | null
  note: string | null
  appointment_id: string | null
  /** Left out of an edit that didn't touch the values. */
  values?: { reading_key: string; numeric_value?: number; passed?: boolean }[]
}

type Val = { text: string; passed: boolean | null }

/** The form is built from the type's readings: a number box or pass / not passed for each. */
export function TestResultForm({
  types,
  initial,
  appointmentId,
  submitLabel,
  busy,
  onSubmit,
}: {
  types: TestType[]
  initial?: TestResult
  appointmentId?: string | null
  submitLabel: string
  busy?: boolean
  onSubmit: (f: ResultFields) => void
}) {
  const [typeId, setTypeId] = useState(initial?.test_type_id ?? '')
  const type = types.find((t) => t.id === typeId)
  const [at, setAt] = useState(() => initial?.taken_at ?? new Date().toISOString())
  const [method, setMethod] = useState(initial?.method ?? '')
  const [note, setNote] = useState(initial?.note ?? '')
  // An edit that leaves the values alone keeps them, even if the test has
  // since gained a reading.
  const [touched, setTouched] = useState(false)
  const [vals, setValsRaw] = useState<Record<string, Val>>(() =>
    Object.fromEntries((initial?.values ?? []).map((v) => [v.reading_key, { text: v.numeric_value != null ? String(v.numeric_value) : '', passed: v.passed ?? null }])),
  )
  const setVals = (v: Record<string, Val>) => {
    setTouched(true)
    setValsRaw(v)
  }
  const methods = type?.readings.flatMap((r) => ((r.options as { methods?: string[] } | null)?.methods ?? [])) ?? []
  const parsed = (type?.readings ?? []).map((r) => {
    const v = vals[r.key] ?? { text: '', passed: null }
    if (r.result_kind === 'pass_fail') return v.passed == null ? null : { reading_key: r.key, passed: v.passed }
    const n = Number(v.text.replace(',', '.'))
    // Numbers can be negative (base excess); scores can't.
    return v.text.trim() === '' || !Number.isFinite(n) || (r.result_kind === 'score' && n < 0) ? null : { reading_key: r.key, numeric_value: n }
  })
  const keepValues = !!initial && !touched
  const complete = !!type && (keepValues || parsed.every(Boolean))
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        if (!complete) return
        onSubmit({
          test_type_id: typeId,
          taken_at: at,
          method: method || null,
          note: note.trim() || null,
          appointment_id: initial ? (initial.appointment_id ?? null) : (appointmentId ?? null),
          values: keepValues ? undefined : (parsed as NonNullable<ResultFields['values']>),
        })
      }}
    >
      {!initial && (
        <label>
          Test
          <select required value={typeId} onChange={(e) => setTypeId(e.target.value)}>
            <option value="" disabled>
              Choose a test
            </option>
            {types.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </select>
        </label>
      )}
      {type?.description && <p className="muted small">{type.description}</p>}
      {type?.readings.map((r) =>
        r.result_kind === 'pass_fail' ? (
          <fieldset key={r.key} className="chips" aria-label={r.label}>
            <legend>{r.label}</legend>
            {[true, false].map((p) => (
              <label key={String(p)} className={vals[r.key]?.passed === p ? 'chip on' : 'chip'}>
                <input type="radio" name={`r-${r.key}`} checked={vals[r.key]?.passed === p} onChange={() => setVals({ ...vals, [r.key]: { text: '', passed: p } })} />
                {p ? 'Pass' : 'Not passed'}
              </label>
            ))}
          </fieldset>
        ) : (
          <label key={r.key}>
            {r.label}
            {r.unit ? ` (${r.unit})` : ''}
            <input
              inputMode="decimal"
              required
              value={vals[r.key]?.text ?? ''}
              onChange={(e) => setVals({ ...vals, [r.key]: { text: e.target.value, passed: null } })}
            />
          </label>
        ),
      )}
      {methods.length > 0 && (
        <fieldset className="chips" aria-label="Method">
          {methods.map((m) => (
            <label key={m} className={method === m ? 'chip on' : 'chip'}>
              <input type="radio" name="method" checked={method === m} onChange={() => setMethod(m)} onClick={() => method === m && setMethod('')} />
              {m}
            </label>
          ))}
        </fieldset>
      )}
      <When label="Taken" value={at} onChange={setAt} />
      <Note value={note} onChange={setNote} />
      <button type="submit" className="primary" disabled={busy || !complete}>
        {submitLabel}
      </button>
    </form>
  )
}
