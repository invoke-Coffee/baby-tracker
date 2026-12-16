import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { describe, send, type User } from '../api'
import { useSettings, type Settings } from '../settings'

const FEATURES: [keyof Settings['features'], string][] = [
  ['breastfeeding', 'Breastfeeding (timed feeds at the breast)'],
  ['bottles', 'Bottles (breast milk and formula)'],
  ['pumping', 'Pumping (the Pump button, last pump and pumping charts)'],
  ['milk_stash', 'Milk stash (pumped milk minus breast-milk bottles; needs pumping)'],
  ['sleep', 'Sleep (naps and night sleep)'],
  ['diapers', 'Diapers'],
  ['baths', 'Baths (the Bath button and last bath)'],
  ['medications', 'Medicines (the Meds quick-log and doses on the status strip)'],
  ['milestones', 'Milestones (CDC checklists on the Health tab)'],
]

const ZONES: string[] = (Intl as unknown as { supportedValuesOf?: (k: string) => string[] }).supportedValuesOf?.('timeZone') ?? []

/** Household settings: everyone sees them, admins change them. */
export function HouseholdSettings({ me }: { me: User }) {
  const s = useSettings()
  // Here, not in the form: the form remounts when the saved settings come back,
  // and "Saved." has to outlive that.
  const save = useSave()
  if (!s.data) return null
  return <Form key={s.data.updated_at} settings={s.data} admin={me.is_admin} save={save} />
}

function useSave() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (body: Partial<Settings>) => send<Settings>('PATCH', '/api/v1/settings', body),
    onSuccess: (s) => {
      qc.setQueryData(['settings'], s)
      qc.invalidateQueries({ queryKey: ['status'] })
      qc.invalidateQueries({ queryKey: ['timeline'] })
      qc.invalidateQueries({ queryKey: ['stats'] })
    },
  })
}

function Form({ settings, admin, save }: { settings: Settings; admin: boolean; save: ReturnType<typeof useSave> }) {
  const [f, setF] = useState(settings)
  const set = <K extends keyof Settings>(k: K, v: Settings[K]) => {
    save.reset()
    setF({ ...f, [k]: v })
  }
  const lim = (k: keyof Settings['timer_limits_minutes'], label: string) => (
    <label>
      {label} (minutes)
      <input
        type="number"
        min={1}
        max={1440}
        disabled={!admin}
        value={f.timer_limits_minutes[k]}
        onChange={(e) => set('timer_limits_minutes', { ...f.timer_limits_minutes, [k]: Number(e.target.value) })}
      />
    </label>
  )
  return (
    <section className="card" id="household">
      <h2>Household settings</h2>
      {!admin && <p className="muted small">Only an admin can change these.</p>}
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault()
          const { time_zone, night_start, night_end, units, side_suggestion, timer_limits_minutes, features } = f
          save.mutate({ time_zone, night_start, night_end, units, side_suggestion, timer_limits_minutes, features })
        }}
      >
        <label>
          Time zone
          <select disabled={!admin} value={f.time_zone} onChange={(e) => set('time_zone', e.target.value)}>
            {(ZONES.includes(f.time_zone) ? ZONES : [f.time_zone, ...ZONES]).map((z) => (
              <option key={z}>{z}</option>
            ))}
          </select>
        </label>
        <div className="row-fields even">
          <label>
            Night starts
            <input type="time" disabled={!admin} value={f.night_start} onChange={(e) => set('night_start', e.target.value)} />
          </label>
          <label>
            Night ends
            <input type="time" disabled={!admin} value={f.night_end} onChange={(e) => set('night_end', e.target.value)} />
          </label>
        </div>
        <p className="muted small">Sleeps that start in this window count as night sleep. Changing it re-tags past sleeps you haven’t tagged by hand.</p>
        <label>
          Volume
          <select disabled={!admin} value={f.units.volume} onChange={(e) => set('units', { ...f.units, volume: e.target.value as Settings['units']['volume'] })}>
            <option value="ml">ml</option>
            <option value="oz">oz</option>
          </select>
        </label>
        <div className="row-fields even">
          <label>
            Weight
            <select disabled={!admin} value={f.units.weight} onChange={(e) => set('units', { ...f.units, weight: e.target.value as Settings['units']['weight'] })}>
              <option value="kg">kg</option>
              <option value="g">g</option>
              <option value="lb_oz">lb and oz</option>
            </select>
          </label>
          <label>
            Length
            <select disabled={!admin} value={f.units.length} onChange={(e) => set('units', { ...f.units, length: e.target.value as Settings['units']['length'] })}>
              <option value="cm">cm</option>
              <option value="in">in</option>
            </select>
          </label>
        </div>
        <label>
          Temperature
          <select
            disabled={!admin}
            value={f.units.temperature}
            onChange={(e) => set('units', { ...f.units, temperature: e.target.value as Settings['units']['temperature'] })}
          >
            <option value="c">°C</option>
            <option value="f">°F</option>
          </select>
        </label>
        <fieldset className="stack">
          <legend>What you track</legend>
          <p className="muted small">Switching one off hides its buttons, cards and charts. Anything already logged stays on the timeline.</p>
          {FEATURES.map(([k, label]) => (
            <label key={k} className="check">
              <input
                type="checkbox"
                disabled={!admin || (k === 'milk_stash' && !f.features.pumping)}
                checked={f.features[k] && (k !== 'milk_stash' || f.features.pumping)}
                onChange={(e) => set('features', { ...f.features, [k]: e.target.checked })}
              />
              {label}
            </label>
          ))}
        </fieldset>
        <label>
          Suggested side for the next feed
          <select
            disabled={!admin}
            value={f.side_suggestion}
            onChange={(e) => set('side_suggestion', e.target.value as Settings['side_suggestion'])}
          >
            <option value="alternate_start">The other side from where the last feed started</option>
            <option value="last_ended">The side the last feed ended on</option>
          </select>
        </label>
        <fieldset className="stack">
          <legend>Ask “Still going?” after</legend>
          <div className="row-fields even">
            {lim('feed', 'Feed')}
            {lim('pump', 'Pump')}
          </div>
          <div className="row-fields even">
            {lim('nap', 'Nap')}
            {lim('night', 'Night sleep')}
          </div>
        </fieldset>
        {admin && (
          <button type="submit" className="primary" disabled={save.isPending}>
            Save household settings
          </button>
        )}
        {save.isSuccess && <p className="ok">Saved.</p>}
        {save.isError && <p className="error">{describe(save.error)}</p>}
      </form>
    </section>
  )
}
