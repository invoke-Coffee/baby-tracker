import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { describe, send } from '../api'
import type { Reading, TestType } from '../records'
import { useTestTypes } from '../settings'
import { slug, uniqueKey } from '../slug'
import { parseNum } from '../units'

type R = { key: string; label: string; result_kind: Reading['result_kind']; unit: string; low: string; high: string; options: Reading['options']; isNew: boolean }

const KINDS: { value: Reading['result_kind']; label: string }[] = [
  { value: 'number', label: 'Number' },
  { value: 'pass_fail', label: 'Pass or not passed' },
  { value: 'score', label: 'Score' },
]

const toR = (r: Reading): R => ({
  key: r.key,
  label: r.label,
  result_kind: r.result_kind,
  unit: r.unit ?? '',
  low: r.normal_low != null ? String(r.normal_low) : '',
  high: r.normal_high != null ? String(r.normal_high) : '',
  options: r.options,
  isNew: false,
})
const blankR = (): R => ({ key: '', label: '', result_kind: 'number', unit: '', low: '', high: '', options: null, isNew: true })
const num = (s: string) => parseNum(s) ?? null

function readingsBody(rs: R[]) {
  const used = new Set<string>()
  return rs.map((r) => {
    let key = r.key || slug(r.label) || 'reading'
    for (let i = 2; !r.key && used.has(key); i++) key = `${slug(r.label) || 'reading'}_${i}`
    used.add(key)
    const numeric = r.result_kind !== 'pass_fail'
    return {
      key,
      label: r.label.trim(),
      result_kind: r.result_kind,
      unit: numeric ? r.unit.trim() || null : null,
      normal_low: numeric ? num(r.low) : null,
      normal_high: numeric ? num(r.high) : null,
      options: r.options ?? null,
    }
  })
}

function summary(t: TestType): string {
  return t.readings
    .map((r) => {
      const range = r.normal_low != null || r.normal_high != null ? ` ${r.normal_low ?? '…'}–${r.normal_high ?? '…'}` : ''
      return `${r.label}${r.unit ? ` (${r.unit})` : ''}${range}`
    })
    .join(' · ')
}

/** Shared by all children. Seeded types can be edited (a normal range from your lab, say) and archived. */
export function TestTypesSettings() {
  const { current, archived } = useTestTypes()
  const qc = useQueryClient()
  const [editing, setEditing] = useState<TestType | 'new' | null>(null)
  const refresh = () => qc.invalidateQueries({ queryKey: ['test-types'] })
  const archive = useMutation({
    mutationFn: (v: { t: TestType; archived: boolean }) => send('PATCH', `/api/v1/test-types/${v.t.id}`, { updated_at: v.t.updated_at, archived: v.archived }),
    onSuccess: refresh,
  })
  return (
    <section className="card" id="tests">
      <h2>Tests</h2>
      <p className="muted small">The tests you can log results for. Normal ranges are blank until you enter the ones on your lab report.</p>
      <ul className="list">
        {(current.data ?? []).map((t) => (
          <li key={t.id}>
            <div>
              <strong>{t.name}</strong>
              <div className="muted small">{summary(t)}</div>
            </div>
            <div className="btns">
              <button onClick={() => setEditing(t)} aria-label={`Edit ${t.name}`}>
                Edit
              </button>
              <button onClick={() => archive.mutate({ t, archived: true })} disabled={archive.isPending} aria-label={`Archive ${t.name}`}>
                Archive
              </button>
            </div>
          </li>
        ))}
      </ul>
      {archive.isError && <p className="error">{describe(archive.error)}</p>}
      {editing ? (
        <TypeForm
          key={editing === 'new' ? 'new' : editing.updated_at}
          type={editing === 'new' ? null : editing}
          onDone={() => {
            setEditing(null)
            refresh()
          }}
          onCancel={() => setEditing(null)}
        />
      ) : (
        <button onClick={() => setEditing('new')}>Add a test</button>
      )}
      {(archived.data?.length ?? 0) > 0 && (
        <details>
          <summary>Archived ({archived.data!.length})</summary>
          <ul className="list">
            {archived.data!.map((t) => (
              <li key={t.id}>
                <strong>{t.name}</strong>
                <button onClick={() => archive.mutate({ t, archived: false })} disabled={archive.isPending}>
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

function TypeForm({ type, onDone, onCancel }: { type: TestType | null; onDone: () => void; onCancel: () => void }) {
  const [name, setName] = useState(type?.name ?? '')
  const [description, setDescription] = useState(type?.description ?? '')
  const [rs, setRs] = useState<R[]>(() => (type ? type.readings.map(toR) : [blankR()]))
  const all = useTestTypes()
  // Archived tests keep their keys too.
  const taken = [...(all.current.data ?? []), ...(all.archived.data ?? [])].map((t) => t.key)
  const badNumber = rs.some((r) => r.result_kind !== 'pass_fail' && (parseNum(r.low) === undefined || parseNum(r.high) === undefined))
  const save = useMutation({
    mutationFn: () => {
      const body = { name: name.trim(), description: description.trim() || null, readings: readingsBody(rs) }
      return type
        ? send('PATCH', `/api/v1/test-types/${type.id}`, { updated_at: type.updated_at, ...body })
        : send('POST', '/api/v1/test-types', { key: uniqueKey(name, taken), ...body })
    },
    onSuccess: onDone,
  })
  const setR = (i: number, p: Partial<R>) => setRs(rs.map((r, j) => (j === i ? { ...r, ...p } : r)))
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
        <input required autoFocus maxLength={100} value={name} onChange={(e) => setName(e.target.value)} />
      </label>
      <label>
        Description (optional)
        <input maxLength={500} value={description} onChange={(e) => setDescription(e.target.value)} />
      </label>
      {rs.map((r, i) => (
        <fieldset key={i} className="stack">
          <legend>Reading {rs.length > 1 ? i + 1 : ''}</legend>
          <label>
            Label
            <input required maxLength={100} value={r.label} onChange={(e) => setR(i, { label: e.target.value })} />
          </label>
          <label>
            Kind
            <select value={r.result_kind} disabled={!r.isNew} onChange={(e) => setR(i, { result_kind: e.target.value as R['result_kind'] })}>
              {KINDS.map((k) => (
                <option key={k.value} value={k.value}>
                  {k.label}
                </option>
              ))}
            </select>
          </label>
          {r.result_kind !== 'pass_fail' && (
            <div className="row-fields even">
              <label>
                Unit
                <input maxLength={20} value={r.unit} onChange={(e) => setR(i, { unit: e.target.value })} />
              </label>
              <label>
                Normal from
                <input inputMode="decimal" value={r.low} onChange={(e) => setR(i, { low: e.target.value })} />
              </label>
              <label>
                to
                <input inputMode="decimal" value={r.high} onChange={(e) => setR(i, { high: e.target.value })} />
              </label>
            </div>
          )}
          {r.isNew && rs.length > 1 && (
            <button type="button" onClick={() => setRs(rs.filter((_, j) => j !== i))}>
              Remove this reading
            </button>
          )}
        </fieldset>
      ))}
      {rs.length < 20 && (
        <button type="button" onClick={() => setRs([...rs, blankR()])}>
          Add a reading
        </button>
      )}
      {badNumber && <p className="error">A normal range needs numbers, like 4.5.</p>}
      {save.isError && <p className="error">{describe(save.error)}</p>}
      <div className="btns">
        <button type="submit" className="primary" disabled={save.isPending || badNumber}>
          {type ? 'Save test' : 'Add test'}
        </button>
        <button type="button" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </form>
  )
}
