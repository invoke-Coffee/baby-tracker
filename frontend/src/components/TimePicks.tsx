import { useState } from 'react'
import { fromLocalInput, toLocalInput } from '../time'

/**
 * "When" as quick picks (now, 5, 10, 15 min ago) plus any other time.
 * `value` is an ISO time, or `undefined` for now. Picks count back from the
 * moment they're tapped.
 */
export function TimePicks({
  label,
  minutes = [5, 10, 15],
  value,
  onChange,
}: {
  label: string
  minutes?: number[]
  value: string | undefined
  onChange: (iso: string | undefined) => void
}) {
  const [pick, setPick] = useState<number | 'other'>(0)
  const active = value === undefined ? 0 : pick
  const choose = (p: number | 'other') => {
    setPick(p)
    if (p === 0) onChange(undefined)
    else if (p === 'other') onChange(value ?? new Date().toISOString())
    else onChange(new Date(Date.now() - p * 60_000).toISOString())
  }
  const chip = (p: number | 'other', text: string) => (
    <label key={p} className={active === p ? 'chip on' : 'chip'}>
      <input type="radio" name={label} checked={active === p} onChange={() => choose(p)} />
      {text}
    </label>
  )
  return (
    <fieldset className="chips" aria-label={label}>
      <legend className="small muted">{label}</legend>
      {chip(0, 'Now')}
      {minutes.map((m) => chip(m, `${m} min ago`))}
      {chip('other', 'Other')}
      {active === 'other' && value && (
        <input
          type="datetime-local"
          aria-label={`${label}: other time`}
          value={toLocalInput(value)}
          onChange={(e) => e.target.value && onChange(fromLocalInput(e.target.value))}
        />
      )}
    </fieldset>
  )
}
