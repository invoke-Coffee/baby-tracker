import { useState } from 'react'
import type { Actions } from '../actions'
import { medView, nextText, type MedView } from '../meds'
import { doseAmount, METHODS, type MedStatus, type TempMethod, type Temperature } from '../records'
import { useNow } from '../now'
import { useOutbox } from '../sync'
import { ago, dayKey } from '../time'
import { fromCc, temperature, toCc, unlessEdited, type TempUnit } from '../units'
import { Note, When } from './Fields'
import { Sheet } from './Sheet'

/**
 * The Meds quick-log: one tap per medicine, plus temperature. Limits only
 * warn: a dose inside the gap shows when the next is allowed, and the button
 * says "Give anyway". The app never suggests a dose; it shows the one the
 * parents set.
 */
export function MedsSheet({
  open,
  onClose,
  meds,
  showMeds,
  actions,
  temp,
  lastTemperature,
  startOn,
}: {
  open: boolean
  onClose: () => void
  meds: MedStatus[]
  showMeds: boolean
  actions: Actions
  temp: TempUnit
  lastTemperature: Temperature | null | undefined
  startOn: 'meds' | 'temperature'
}) {
  const [view, setView] = useState<'meds' | 'temperature' | null>(null)
  const shown = view ?? (showMeds ? startOn : 'temperature')
  const close = () => {
    setView(null)
    onClose()
  }
  const pending = useOutbox().pending
  const now = useNow()
  const today = dayKey(new Date(now).toISOString())
  const views = meds.map((m) => medView(m, pending, now, (iso) => dayKey(iso) === today))
  return (
    <Sheet open={open} onClose={close} title={shown === 'meds' ? 'Medicine' : 'Temperature'}>
      {shown === 'meds' ? (
        <>
          {views.length === 0 && <p className="muted">No medicines yet. Add them in Settings.</p>}
          <ul className="meds">
            {views.map((v) => (
              <MedRow
                key={v.status.medication.id}
                v={v}
                now={now}
                onGive={() => {
                  void actions.dose(v.status.medication)
                  close()
                }}
              />
            ))}
          </ul>
          <button className="link" onClick={() => setView('temperature')}>
            Log a temperature
          </button>
        </>
      ) : (
        <>
          {lastTemperature && (
            <p className="muted small">
              Last: {temperature(lastTemperature.temp_cc, temp)}, {ago(lastTemperature.taken_at)}
            </p>
          )}
          <TemperatureForm
            unit={temp}
            submitLabel="Save"
            onSubmit={(t) => {
              void actions.temperature(t)
              close()
            }}
          />
          {showMeds && (
            <button className="link" onClick={() => setView('meds')}>
              Medicines
            </button>
          )}
        </>
      )}
    </Sheet>
  )
}

function MedRow({ v, now, onGive }: { v: MedView; now: number; onGive: () => void }) {
  const m = v.status.medication
  const early = !!v.nextAt
  const amount = doseAmount(m.dose, m.dose_unit)
  return (
    <li className="med">
      <div>
        <strong>{m.name}</strong>
        <div className="muted small">
          {m.daily
            ? v.givenToday
              ? 'Done today'
              : 'Not yet today'
            : v.lastGivenAt
              ? `Last ${ago(v.lastGivenAt, now)}`
              : 'Not given yet'}
          {v.pending && ' · waiting to send'}
        </div>
        {early && <p className="notice small">{nextText(v.nextAt!, now)}. The limit you set is a warning only.</p>}
      </div>
      <button className={early ? '' : 'primary'} onClick={onGive} aria-label={`${early ? 'Give anyway' : 'Give'} ${amount} of ${m.name}`}>
        {early ? 'Give anyway' : 'Give'} {amount}
      </button>
    </li>
  )
}

export type TemperatureFields = { temp_cc: number; method: TempMethod; taken_at: string; note: string }

export function TemperatureForm({
  unit,
  initial,
  submitLabel,
  onSubmit,
  busy,
}: {
  unit: TempUnit
  initial?: Partial<TemperatureFields>
  submitLabel: string
  onSubmit: (t: TemperatureFields) => void
  busy?: boolean
}) {
  const shown = initial?.temp_cc != null ? fromCc(initial.temp_cc, unit).toFixed(1) : ''
  const [text, setText] = useState(shown)
  const [method, setMethod] = useState<TempMethod>(initial?.method ?? 'armpit')
  const [at, setAt] = useState(() => initial?.taken_at ?? new Date().toISOString())
  const [note, setNote] = useState(initial?.note ?? '')
  const [lo, hi] = unit === 'f' ? [86, 113] : [30, 45]
  const value = Number(text.replace(',', '.'))
  const ok = text.trim() !== '' && Number.isFinite(value) && value >= lo && value <= hi
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        // Untouched, the stored value stays: re-reading "99.0" °F would move it.
        if (ok) onSubmit({ temp_cc: unlessEdited(text, shown, initial?.temp_cc ?? 0, () => toCc(value, unit)), method, taken_at: at, note })
      }}
    >
      <label>
        Temperature (°{unit === 'f' ? 'F' : 'C'})
        <input type="text" inputMode="decimal" required value={text} onChange={(e) => setText(e.target.value)} aria-describedby="temp-range" />
      </label>
      <span id="temp-range" className={text && !ok ? 'error small' : 'muted small'}>
        {lo} to {hi} °{unit === 'f' ? 'F' : 'C'}
      </span>
      <fieldset className="chips" aria-label="Method">
        {METHODS.map((m) => (
          <label key={m.method} className={method === m.method ? 'chip on' : 'chip'}>
            <input type="radio" name="temp-method" checked={method === m.method} onChange={() => setMethod(m.method)} />
            {m.label}
          </label>
        ))}
      </fieldset>
      <When label="When" value={at} onChange={setAt} />
      <Note value={note} onChange={setNote} />
      <button type="submit" className="primary" disabled={busy || !ok}>
        {submitLabel}
      </button>
    </form>
  )
}
