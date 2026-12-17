import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { api, call, describe, type User } from '../api'
import { useChildren, type Child } from '../child'
import { fromLocalInput, toLocalInput } from '../time'
import { Sheet } from './Sheet'

type Fields = { name: string; born: string; weeks: string; days: string; sex: 'female' | 'male' }

const blank: Fields = { name: '', born: '', weeks: '', days: '', sex: 'female' }

const fieldsOf = (c: Child): Fields => ({
  name: c.name,
  born: toLocalInput(c.born_at),
  weeks: c.gestational_age_days == null ? '' : String(Math.floor(c.gestational_age_days / 7)),
  days: c.gestational_age_days == null ? '' : String(c.gestational_age_days % 7),
  sex: c.sex,
})

const gestation = (f: Fields) => (f.weeks ? Number(f.weeks) * 7 + Number(f.days || 0) : null)

export function ChildrenSettings({ me }: { me: User }) {
  const qc = useQueryClient()
  const children = useChildren()
  const [editing, setEditing] = useState<Child | null>(null)
  const [adding, setAdding] = useState(false)
  const refresh = () => qc.invalidateQueries({ queryKey: ['children'] })
  const add = useMutation({
    mutationFn: (f: Fields) =>
      call(api.POST('/api/v1/children', { body: { name: f.name, born_at: fromLocalInput(f.born), sex: f.sex, gestational_age_days: gestation(f) } })),
    onSuccess: () => {
      setAdding(false)
      refresh()
    },
  })
  const list = children.data ?? []
  return (
    <section className="card" id="children">
      <h2>Children</h2>
      <ul className="list">
        {list.map((c) => (
          <li key={c.id}>
            <div>
              <strong>{c.name}</strong>
              <div className="muted small">
                Born {new Date(c.born_at).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' })}
                {c.gestational_age_days != null && ` · at ${Math.floor(c.gestational_age_days / 7)}+${c.gestational_age_days % 7} weeks`}
              </div>
            </div>
            {me.is_admin && (
              <button aria-label={`Edit ${c.name}`} onClick={() => setEditing(c)}>
                Edit
              </button>
            )}
          </li>
        ))}
      </ul>
      {me.is_admin &&
        (list.length === 0 || adding ? (
          <>
            <h3>{list.length === 0 ? 'Add your baby' : 'Add another child'}</h3>
            <ChildForm initial={blank} submitLabel="Add" busy={add.isPending} error={add.error} onSubmit={(f) => add.mutate(f)} />
            {adding && <button onClick={() => setAdding(false)}>Cancel</button>}
          </>
        ) : (
          <button onClick={() => setAdding(true)}>Add another child</button>
        ))}
      <Sheet open={!!editing} onClose={() => setEditing(null)} title={editing ? `Edit ${editing.name}` : ''}>
        {editing && (
          <EditChild
            key={editing.id}
            child={editing}
            onDone={() => {
              setEditing(null)
              refresh()
            }}
          />
        )}
      </Sheet>
    </section>
  )
}

function EditChild({ child, onDone }: { child: Child; onDone: () => void }) {
  const before = fieldsOf(child)
  const save = useMutation({
    mutationFn: (f: Fields) => {
      // Only what changed: an untouched birth time keeps its seconds.
      const body: Record<string, unknown> = {}
      if (f.name.trim() !== child.name) body.name = f.name.trim()
      if (f.born !== before.born) body.born_at = fromLocalInput(f.born)
      if (gestation(f) !== (child.gestational_age_days ?? null)) body.gestational_age_days = gestation(f)
      if (f.sex !== child.sex) body.sex = f.sex
      return call(api.PATCH('/api/v1/children/{id}', { params: { path: { id: child.id } }, body }))
    },
    onSuccess: onDone,
  })
  return <ChildForm initial={before} submitLabel="Save" busy={save.isPending} error={save.error} onSubmit={(f) => save.mutate(f)} />
}

function ChildForm({
  initial,
  submitLabel,
  busy,
  error,
  onSubmit,
}: {
  initial: Fields
  submitLabel: string
  busy: boolean
  error: unknown
  onSubmit: (f: Fields) => void
}) {
  const [f, setF] = useState(initial)
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        onSubmit(f)
      }}
    >
      <label>
        Name
        <input required maxLength={100} value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
      </label>
      <label>
        Born (date and time)
        <input type="datetime-local" required value={f.born} onChange={(e) => setF({ ...f, born: e.target.value })} />
      </label>
      <div className="row-fields">
        <label>
          Born at weeks <span className="muted">(optional)</span>
          <input type="number" inputMode="numeric" min={22} max={44} value={f.weeks} onChange={(e) => setF({ ...f, weeks: e.target.value })} />
        </label>
        <label>
          + days
          <input type="number" inputMode="numeric" min={0} max={6} value={f.days} onChange={(e) => setF({ ...f, days: e.target.value })} />
        </label>
      </div>
      <fieldset className="chips" aria-label="Sex">
        {(['female', 'male'] as const).map((s) => (
          <label key={s} className={f.sex === s ? 'chip on' : 'chip'}>
            <input type="radio" name={`sex-${submitLabel}`} checked={f.sex === s} onChange={() => setF({ ...f, sex: s })} />
            {s === 'female' ? 'Girl' : 'Boy'}
          </label>
        ))}
      </fieldset>
      <p className="muted small">Sex picks the WHO growth chart.</p>
      {error != null && <p className="error">{describe(error)}</p>}
      <button type="submit" className="primary" disabled={busy}>
        {submitLabel}
      </button>
    </form>
  )
}
