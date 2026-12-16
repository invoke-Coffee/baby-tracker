import { useState } from 'react'
import { inRange } from '../growth'
import type { MeasurementSource, MeasurementType } from '../records'
import { fromLbOz, fromMm, toLbOz, toMm, unlessEdited, type LengthUnit, type WeightUnit } from '../units'
import { Note, When } from './Fields'
import { Sheet } from './Sheet'

const num = (s: string) => (s.trim() === '' ? null : Number(s.replace(',', '.')))

/** A weight typed in kg, g, or lb and oz; `null` while empty, `NaN` when unreadable. */
export function WeightInput({ unit, g, onChange, label = 'Weight' }: { unit: WeightUnit; g: number | null; onChange: (g: number | null) => void; label?: string }) {
  const init = g == null ? null : unit === 'lb_oz' ? toLbOz(g) : null
  const [a, setA] = useState(g == null ? '' : unit === 'kg' ? String(g / 1000) : unit === 'g' ? String(g) : String(init!.lb))
  const [b, setB] = useState(init ? String(init.oz) : '')
  // The texts shown at first: typed back unchanged, the stored grams stay.
  const [shown] = useState(() => `${a}|${b}`)
  const emit = (x: string, y: string) => {
    if (g != null && `${x}|${unit === 'lb_oz' ? y : b}` === shown) return onChange(g)
    if (unit !== 'lb_oz') {
      const v = num(x)
      return onChange(v == null ? null : Math.round(unit === 'kg' ? v * 1000 : v))
    }
    const lb = num(x)
    const oz = num(y)
    onChange(lb == null && oz == null ? null : fromLbOz(lb ?? 0, oz ?? 0))
  }
  if (unit !== 'lb_oz')
    return (
      <label>
        {label} ({unit})
        <input
          inputMode="decimal"
          value={a}
          onChange={(e) => {
            setA(e.target.value)
            emit(e.target.value, '')
          }}
        />
      </label>
    )
  return (
    <fieldset className="row-fields even">
      <legend>{label}</legend>
      <label>
        lb
        <input
          inputMode="numeric"
          value={a}
          onChange={(e) => {
            setA(e.target.value)
            emit(e.target.value, b)
          }}
        />
      </label>
      <label>
        oz
        <input
          inputMode="decimal"
          value={b}
          onChange={(e) => {
            setB(e.target.value)
            emit(a, e.target.value)
          }}
        />
      </label>
    </fieldset>
  )
}

export function LengthInput({ unit, mm, onChange, label }: { unit: LengthUnit; mm: number | null; onChange: (mm: number | null) => void; label: string }) {
  const [a, setA] = useState(mm == null ? '' : String(fromMm(mm, unit)))
  const [shown] = useState(a)
  return (
    <label>
      {label} ({unit})
      <input
        inputMode="decimal"
        value={a}
        onChange={(e) => {
          setA(e.target.value)
          const v = num(e.target.value)
          onChange(unlessEdited(e.target.value, shown, mm, () => (v == null ? null : toMm(v, unit))))
        }}
      />
    </label>
  )
}

export function SourcePick({ value, onChange }: { value: MeasurementSource; onChange: (s: MeasurementSource) => void }) {
  return (
    <fieldset className="chips" aria-label="Measured by">
      {(['doctor', 'home'] as const).map((s) => (
        <label key={s} className={value === s ? 'chip on' : 'chip'}>
          <input type="radio" name="measure-source" checked={value === s} onChange={() => onChange(s)} />
          {s === 'doctor' ? 'Doctor' : 'At home'}
        </label>
      ))}
    </fieldset>
  )
}

export type NewMeasurements = { values: { type: MeasurementType; value: number }[]; measured_at: string; source: MeasurementSource; note: string }

/** Weight, length and head at once; empty ones are skipped. */
export function MeasurementSheet({
  open,
  onClose,
  onSave,
  weightUnit,
  lengthUnit,
  initial,
  title = 'Add measurements',
}: {
  open: boolean
  onClose: () => void
  onSave: (m: NewMeasurements) => void
  weightUnit: WeightUnit
  lengthUnit: LengthUnit
  initial?: { measured_at?: string; source?: MeasurementSource }
  title?: string
}) {
  return (
    <Sheet open={open} onClose={onClose} title={title}>
      {open && <Form key={initial?.measured_at ?? 'now'} {...{ onSave, onClose, weightUnit, lengthUnit, initial }} />}
    </Sheet>
  )
}

function Form({
  onSave,
  onClose,
  weightUnit,
  lengthUnit,
  initial,
}: {
  onSave: (m: NewMeasurements) => void
  onClose: () => void
  weightUnit: WeightUnit
  lengthUnit: LengthUnit
  initial?: { measured_at?: string; source?: MeasurementSource }
}) {
  const [at, setAt] = useState(() => initial?.measured_at ?? new Date().toISOString())
  const [source, setSource] = useState<MeasurementSource>(initial?.source ?? 'home')
  const [w, setW] = useState<number | null>(null)
  const [l, setL] = useState<number | null>(null)
  const [h, setH] = useState<number | null>(null)
  const [note, setNote] = useState('')
  const values = (
    [
      ['weight_g', w],
      ['length_mm', l],
      ['head_mm', h],
    ] as const
  ).filter((x): x is [MeasurementType, number] => x[1] != null)
  const bad = values.filter(([t, v]) => !inRange(t, v)).map(([t]) => t)
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        if (!values.length || bad.length) return
        onSave({ values: values.map(([type, value]) => ({ type, value })), measured_at: at, source, note })
        onClose()
      }}
    >
      <WeightInput unit={weightUnit} g={null} onChange={setW} />
      {bad.includes('weight_g') && <p className="error small">That weight looks wrong.</p>}
      <LengthInput unit={lengthUnit} mm={null} onChange={setL} label="Length" />
      {bad.includes('length_mm') && <p className="error small">That length looks wrong.</p>}
      <LengthInput unit={lengthUnit} mm={null} onChange={setH} label="Head" />
      {bad.includes('head_mm') && <p className="error small">That head measurement looks wrong.</p>}
      <SourcePick value={source} onChange={setSource} />
      <When label="When" value={at} onChange={setAt} />
      <Note value={note} onChange={setNote} />
      <button type="submit" className="primary" disabled={!values.length || bad.length > 0}>
        Save
      </button>
    </form>
  )
}
