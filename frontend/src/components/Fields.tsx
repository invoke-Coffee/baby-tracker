import { fromLocalInput, toLocalInput } from '../time'
import { fromMl, toMl, type VolumeUnit } from '../units'

/** A labelled date and time, as ISO. */
export function When({ label, value, onChange }: { label: string; value: string; onChange: (iso: string) => void }) {
  return (
    <label>
      {label}
      <input type="datetime-local" required value={toLocalInput(value)} onChange={(e) => e.target.value && onChange(fromLocalInput(e.target.value))} />
    </label>
  )
}

/** A volume typed in the household unit, held as ml (or null when empty). */
export function Volume({
  label,
  ml,
  unit,
  onChange,
  required,
}: {
  label: string
  ml: number | null
  unit: VolumeUnit
  onChange: (ml: number | null) => void
  required?: boolean
}) {
  return (
    <label>
      {label} ({unit})
      <input
        type="number"
        inputMode="decimal"
        min={0}
        step={unit === 'oz' ? 0.1 : 5}
        required={required}
        value={ml == null ? '' : fromMl(ml, unit)}
        onChange={(e) => onChange(e.target.value === '' ? null : toMl(Number(e.target.value), unit))}
      />
    </label>
  )
}

export function Note({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  return (
    <label>
      Note
      <textarea maxLength={1000} rows={2} value={value} onChange={(e) => onChange(e.target.value)} />
    </label>
  )
}
