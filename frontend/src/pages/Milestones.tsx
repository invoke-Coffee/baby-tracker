import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { Link } from 'react-router'
import { api, call, describe, send } from '../api'
import { useChild } from '../child'
import { Sheet } from '../components/Sheet'
import { ageWords, CATEGORY, checklistName, sectionOrder, type Category } from '../milestones'
import type { ChildMilestone as Item } from '../records'

const day = (ymd: string) => new Date(`${ymd}T12:00:00`).toLocaleDateString([], { dateStyle: 'medium' })

/** CDC milestone checklists for the child's age, with marks. */
export default function Milestones() {
  const { child } = useChild()
  const qc = useQueryClient()
  const q = useQuery({
    queryKey: ['milestones', child?.id],
    enabled: !!child,
    queryFn: () => call(api.GET('/api/v1/children/{id}/milestones', { params: { path: { id: child!.id } } })),
  })
  const [editing, setEditing] = useState<Item | null>(null)
  const key = ['milestones', child?.id]
  const refresh = () => qc.invalidateQueries({ queryKey: ['milestones'] })
  // Show the change at once; put it back if the server refuses.
  const optimistic = (id: string, change: Partial<Item>) => {
    // A refetch already on its way would put the old state back.
    void qc.cancelQueries({ queryKey: key })
    const before = qc.getQueryData<typeof q.data>(key)
    if (before) qc.setQueryData(key, { ...before, milestones: before.milestones.map((x) => (x.id === id ? { ...x, ...change } : x)) })
    return { before }
  }
  const rollback = <V,>(_e: unknown, _v: V, ctx: { before: typeof q.data } | undefined) => ctx?.before && qc.setQueryData(key, ctx.before)
  const mark = useMutation({
    mutationFn: (v: { id: string; achieved_on: string; note?: string | null }) =>
      send('PUT', `/api/v1/children/${child!.id}/milestones/${v.id}`, { achieved_on: v.achieved_on, note: v.note }),
    onMutate: (v: { id: string; achieved_on: string; note?: string | null }) => optimistic(v.id, v.note === undefined ? { achieved_on: v.achieved_on } : { achieved_on: v.achieved_on, note: v.note }),
    onError: rollback,
    onSettled: refresh,
  })
  const unmark = useMutation({
    mutationFn: (id: string) => send('DELETE', `/api/v1/children/${child!.id}/milestones/${id}`),
    onMutate: (id: string) => optimistic(id, { achieved_on: null, note: null }),
    onError: rollback,
    onSettled: refresh,
  })
  const m = q.data
  const ages = m ? [...new Set(m.milestones.map((x) => x.typical_age_months))] : []
  const order = m ? sectionOrder(ages, m.current, m.next) : []
  return (
    <main className="page">
      <Link to="/health" className="back">
        ← Health
      </Link>
      <h1>Milestones</h1>
      {q.isError && <p className="error">{describe(q.error)}</p>}
      {m && child && (
        <>
          <p>
            {child.name} is {ageWords(Number(m.age_days))} old
            {m.corrected_age_days != null && (
              <>
                {' '}
                (<strong>{ageWords(Number(m.corrected_age_days))} corrected</strong>, for being born early; the checklists use the corrected age until two)
              </>
            )}
            .
          </p>
          {(mark.isError || unmark.isError) && <p className="error">{describe(mark.error ?? unmark.error)}</p>}
          {order.map((age) => {
            const items = m.milestones.filter((x) => x.typical_age_months === age)
            const done = items.filter((x) => x.achieved_on).length
            const label = age === m.current ? `Due by ${checklistName(age)}` : age === m.next ? `Coming up: ${checklistName(age)}` : checklistName(age)
            return (
              <details key={age} className="card milestones" open={age === m.current || age === m.next}>
                <summary>
                  <strong>{label}</strong>{' '}
                  <span className="muted small">
                    {done} of {items.length} marked
                  </span>
                </summary>
                {(Object.keys(CATEGORY) as Category[]).map((cat) => {
                  const inCat = items.filter((x) => x.category === cat)
                  if (!inCat.length) return null
                  return (
                    <div key={cat}>
                      <h3 className="small muted">{CATEGORY[cat]}</h3>
                      <ul className="checklist">
                        {inCat.map((x) => (
                          <li key={x.id}>
                            <label>
                              <input
                                type="checkbox"
                                checked={!!x.achieved_on}
                                onChange={(e) => (e.target.checked ? mark.mutate({ id: x.id, achieved_on: m.today }) : unmark.mutate(x.id))}
                              />
                              <span>{x.description}</span>
                            </label>
                            {x.achieved_on && (
                              <button className="link small" onClick={() => setEditing(x)} aria-label={`Change the date or note: ${x.description}`}>
                                {day(x.achieved_on)}
                                {x.note && ' · note'}
                              </button>
                            )}
                          </li>
                        ))}
                      </ul>
                    </div>
                  )
                })}
              </details>
            )
          })}
          <p className="muted small">
            From the CDC’s “Learn the Signs. Act Early.” checklists: most children (3 in 4) do these by the age shown. If something worries you, ask the doctor
            rather than wait.
          </p>
        </>
      )}
      <Sheet open={!!editing} onClose={() => setEditing(null)} title="Milestone">
        {editing && m && (
          <MarkForm
            item={editing}
            min={m.born_on}
            max={m.today}
            busy={mark.isPending}
            onSave={(v) => mark.mutate({ id: editing.id, ...v }, { onSuccess: () => setEditing(null) })}
            onRemove={() => unmark.mutate(editing.id, { onSuccess: () => setEditing(null) })}
          />
        )}
      </Sheet>
    </main>
  )
}

function MarkForm({
  item,
  min,
  max,
  busy,
  onSave,
  onRemove,
}: {
  item: Item
  min: string
  max: string
  busy: boolean
  onSave: (v: { achieved_on: string; note: string | null }) => void
  onRemove: () => void
}) {
  const [date, setDate] = useState(item.achieved_on ?? max)
  const [note, setNote] = useState(item.note ?? '')
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        onSave({ achieved_on: date, note: note.trim() || null })
      }}
    >
      <p>{item.description}</p>
      <label>
        Date
        <input type="date" required min={min} max={max} value={date} onChange={(e) => setDate(e.target.value)} />
      </label>
      <label>
        Note
        <textarea maxLength={1000} rows={3} value={note} onChange={(e) => setNote(e.target.value)} />
      </label>
      <button type="submit" className="primary" disabled={busy}>
        Save
      </button>
      <button type="button" className="danger" onClick={onRemove} disabled={busy}>
        Remove the mark
      </button>
    </form>
  )
}
