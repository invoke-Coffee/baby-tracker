import { useState } from 'react'
import { readPref, writePref, type NightPref } from '../night'

const CHOICES: { value: NightPref; label: string }[] = [
  { value: 'auto', label: 'During the night window' },
  { value: 'on', label: 'Always' },
  { value: 'off', label: 'Never' },
]

/** Settings kept on this phone only. */
export function DeviceSettings() {
  const [pref, setPref] = useState(readPref)
  return (
    <section className="card">
      <h2>This phone</h2>
      <fieldset className="chips" aria-label="Night colours">
        <legend className="small muted">Dim night colours</legend>
        {CHOICES.map((c) => (
          <label key={c.value} className={pref === c.value ? 'chip on' : 'chip'}>
            <input
              type="radio"
              name="night-pref"
              checked={pref === c.value}
              onChange={() => {
                setPref(c.value)
                writePref(c.value)
              }}
            />
            {c.label}
          </label>
        ))}
      </fieldset>
    </section>
  )
}
