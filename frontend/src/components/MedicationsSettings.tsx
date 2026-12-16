import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { describe, send } from '../api'
import { useChild } from '../child'
import { doseAmount, type Medication } from '../records'
import { useMedications, useSettings } from '../settings'
import { invalidateRecords } from '../sync'
import { parseNum } from '../units'

type Fields = { name: string; dose: string; dose_unit: string; min_gap_hours: string; max_per_day: string; daily: boolean }

const blank: Fields = { name: '', dose: '', dose_unit: 'ml', min_gap_hours: '', max_per_day: '', daily: false }

function toFields(m: Medication): Fields {
  return {
    name: m.name,
    dose: String(m.dose),
    dose_unit: m.dose_unit,
    min_gap_hours: m.min_gap_minutes ? String(Math.round((m.min_gap_minutes / 60) * 100) / 100) : '',
    max_per_day: m.max_per_day ? String(m.max_per_day) : '',
    daily: m.daily,
  }
}

const num = (s: string) => parseNum(s) ?? null

function toBody(f: Fields) {
  const gap = num(f.min_gap_hours)
  return {
    name: f.name.trim(),
    dose: num(f.dose) ?? 0,
    dose_unit: f.dose_unit.trim(),
    min_gap_minutes: gap == null ? null : Math.round(gap * 60),
    max_per_day: num(f.max_per_day),
    daily: f.daily,
  }
}

function limits(m: Medication): string {
  const parts = [doseAmount(m.dose, m.dose_unit)]
  if (m.daily) parts.push('daily')
  if (m.min_gap_minutes) parts.push(`at least ${Math.round((m.min_gap_minutes / 60) * 100) / 100} h apart`)
  if (m.max_per_day) parts.push(`at most ${m.max_per_day} in 24 h`)
  return parts.join(' · ')
}

/** A child's medicines: the dose and limits the parents set. The app never suggests one. */
export function MedicationsSettings() {
  const { child } = useChild()
  const on = useSettings().data?.features.medications ?? true
  const { current, archived } = useMedications(child?.id)
  const qc = useQueryClient()
  const [editing, setEditing] = useState<Medication | 'new' | null>(null)
  const refresh = () => {
    qc.invalidateQueries({ queryKey: ['medications'] })
    invalidateRecords(qc)
  }
  const archive = useMutation({
    mutationFn: (v: { m: Medication; archived: boolean }) => send('PATCH', `/api/v1/medications/${v.m.id}`, { updated_at: v.m.updated_at, archived: v.archived }),
    onSuccess: refresh,
  })
  if (!child || !on) return null
  return (
    <section className="card" id="medicines">
      <h2>Medicines for {child.name}</h2>
      <p className="muted small">Enter the dose and limits from the doctor or the label. The app warns when a dose is early or over the daily limit, but never blocks one.</p>
      <ul className="list">
        {(current.data ?? []).map((m) => (
          <li key={m.id}>
            <div>
              <strong>{m.name}</strong>
              <div className="muted small">{limits(m)}</div>
            </div>
            <div className="btns">
              <button onClick={() => setEditing(m)}>Edit</button>
              <button onClick={() => archive.mutate({ m, archived: true })} disabled={archive.isPending}>
                Archive
              </button>
            </div>
          </li>
        ))}
      </ul>
      {archive.isError && <p className="error">{describe(archive.error)}</p>}
      {editing ? (
        <MedForm
          key={editing === 'new' ? 'new' : editing.updated_at}
          childId={child.id}
          med={editing === 'new' ? null : editing}
          onDone={() => {
            setEditing(null)
            refresh()
          }}
          onCancel={() => setEditing(null)}
        />
      ) : (
        <button onClick={() => setEditing('new')}>Add a medicine</button>
      )}
      {(archived.data?.length ?? 0) > 0 && (
        <details>
          <summary>Archived ({archived.data!.length})</summary>
          <ul className="list">
            {archived.data!.map((m) => (
              <li key={m.id}>
                <div>
                  <strong>{m.name}</strong>
                  <div className="muted small">{limits(m)}</div>
                </div>
                <button onClick={() => archive.mutate({ m, archived: false })} disabled={archive.isPending}>
                  Unarchive
                </button>
              </li>
            ))}
          </ul>
        </details>
      )}
    </section>
  )
}

function MedForm({ childId, med, onDone, onCancel }: { childId: string; med: Medication | null; onDone: () => void; onCancel: () => void }) {
  const [f, setF] = useState<Fields>(med ? toFields(med) : blank)
  const save = useMutation({
    mutationFn: () =>
      med
        ? send('PATCH', `/api/v1/medications/${med.id}`, { updated_at: med.updated_at, ...toBody(f) })
        : send('POST', '/api/v1/medications', { child_id: childId, ...toBody(f) }),
    onSuccess: onDone,
  })
  const badNumber = [f.dose, f.min_gap_hours, f.max_per_day].some((s) => parseNum(s) === undefined)
  const set = (k: keyof Fields) => (e: React.ChangeEvent<HTMLInputElement>) => setF({ ...f, [k]: e.target.type === 'checkbox' ? e.target.checked : e.target.value })
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        if (!badNumber) save.mutate()
      }}
    >
      <label>
        Name
        <input required autoFocus maxLength={100} value={f.name} onChange={set('name')} />
      </label>
      <div className="row-fields even">
        <label>
          Dose
          <input required inputMode="decimal" value={f.dose} onChange={set('dose')} />
        </label>
        <label>
          Unit
          <input required maxLength={20} list="dose-units" value={f.dose_unit} onChange={set('dose_unit')} />
          <datalist id="dose-units">
            <option value="ml" />
            <option value="drop" />
            <option value="mg" />
          </datalist>
        </label>
      </div>
      <div className="row-fields even">
        <label>
          At least this many hours apart (optional)
          <input inputMode="decimal" value={f.min_gap_hours} onChange={set('min_gap_hours')} />
        </label>
        <label>
          At most this many in 24 hours (optional)
          <input inputMode="numeric" value={f.max_per_day} onChange={set('max_per_day')} />
        </label>
      </div>
      <label className="check">
        <input type="checkbox" checked={f.daily} onChange={set('daily')} />
        Once a day (shows done or not done for today)
      </label>
      {badNumber && <p className="error">The dose and limits need numbers, like 2.5.</p>}
      {save.isError && <p className="error">{describe(save.error)}</p>}
      <div className="btns">
        <button type="submit" className="primary" disabled={save.isPending || badNumber}>
          {med ? 'Save medicine' : 'Add medicine'}
        </button>
        <button type="button" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </form>
  )
}
