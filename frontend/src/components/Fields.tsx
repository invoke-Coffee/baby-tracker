import { atMinute, localDate, minuteLabel, minuteOfDay, stepMinutes } from '../time'
import { fromMl, toMl, type VolumeUnit } from '../units'

/**
 * A date and a time in 15-minute steps, as ISO. A time logged between steps
 * (such as "now") stays as it was until another time is picked.
 */
export function DateTime({ label, value, onChange }: { label: string; value: string; onChange: (iso: string) => void }) {
  const minute = minuteOfDay(value)
  return (
    <span className="datetime">
      <input type="date" required aria-label={`${label} date`} value={localDate(value)} onChange={(e) => e.target.value && onChange(atMinute(e.target.value, minute))} />
      <select aria-label={`${label} time`} value={minute} onChange={(e) => onChange(atMinute(localDate(value), Number(e.target.value)))}>
        {stepMinutes(15, minute).map((m) => (
          <option key={m} value={m}>
            {minuteLabel(m)}
          </option>
        ))}
      </select>
    </span>
  )
}

/** A labelled date and time, as ISO. */
export function When({ label, value, onChange }: { label: string; value: string; onChange: (iso: string) => void }) {
  return (
    <div className="field" role="group" aria-label={label}>
      <span>{label}</span>
      <DateTime label={label} value={value} onChange={onChange} />
    </div>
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
