import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { api, call, describe, type User } from '../api'
import { useChildren } from '../child'
import { fromLocalInput } from '../time'

export function ChildrenSettings({ me }: { me: User }) {
  const qc = useQueryClient()
  const children = useChildren()
  const [f, setF] = useState({ name: '', born: '', weeks: '', days: '', sex: 'female' as 'female' | 'male' })
  const add = useMutation({
    mutationFn: () => {
      const ga = f.weeks ? Number(f.weeks) * 7 + Number(f.days || 0) : null
      return call(
        api.POST('/api/v1/children', {
          body: { name: f.name, born_at: fromLocalInput(f.born), sex: f.sex, gestational_age_days: ga },
        }),
      )
    },
    onSuccess: () => {
      setF({ name: '', born: '', weeks: '', days: '', sex: 'female' })
      qc.invalidateQueries({ queryKey: ['children'] })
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
          </li>
        ))}
      </ul>
      {me.is_admin && list.length === 0 && (
        <form
          className="stack"
          onSubmit={(e) => {
            e.preventDefault()
            add.mutate()
          }}
        >
          <h3>Add your baby</h3>
          <label>
            Name
            <input required value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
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
                <input type="radio" name="sex" checked={f.sex === s} onChange={() => setF({ ...f, sex: s })} />
                {s === 'female' ? 'Girl' : 'Boy'}
              </label>
            ))}
          </fieldset>
          <p className="muted small">Sex picks the WHO growth chart.</p>
          {add.isError && <p className="error">{describe(add.error)}</p>}
          <button type="submit" className="primary" disabled={add.isPending}>
            Add
          </button>
        </form>
      )}
    </section>
  )
}
