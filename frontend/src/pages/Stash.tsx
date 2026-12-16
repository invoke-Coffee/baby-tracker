import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { Link } from 'react-router'
import { api, call, describe, send } from '../api'
import { useChildren } from '../child'
import { Sheet } from '../components/Sheet'
import { useVolumeUnit } from '../settings'
import { invalidateRecords } from '../sync'
import { useToast } from '../toast-context'
import { toMl, volume } from '../units'

const when = (iso: string) => new Date(iso).toLocaleString([], { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' })

/** The household's milk stash: pumped milk minus breast-milk bottles, plus corrections. */
export default function Stash() {
  const unit = useVolumeUnit()
  const qc = useQueryClient()
  const toast = useToast()
  const children = useChildren().data ?? []
  const [form, setForm] = useState<null | 'out' | 'correct'>(null)
  const stash = useQuery({ queryKey: ['stash'], queryFn: () => call(api.GET('/api/v1/milk-stash')) })
  const undo = useMutation({
    mutationFn: (id: string) => send('DELETE', `/api/v1/milk-stash/adjustments/${id}`),
    onSuccess: () => {
      invalidateRecords(qc)
      toast({ message: 'Adjustment removed' })
    },
  })
  if (stash.isError) return <p className="center error">{describe(stash.error)}</p>
  const s = stash.data
  const name = (id?: string | null) => (children.length > 1 ? children.find((c) => c.id === id)?.name : undefined)
  return (
    <main className="page">
      <Link to="/" className="back">
        ← Home
      </Link>
      <h1>Milk stash</h1>
      <section className="card stash-total">
        <span className="label">Should be in the fridge and freezer</span>
        <strong className="big-number">{s ? volume(Number(s.total_ml), unit) : '…'}</strong>
        <p className="muted small">Pumped milk adds to it; breast-milk bottles take off the amount prepared, but never below zero (that milk wasn’t logged as pumped). Set it to what’s really there whenever it doesn’t match.</p>
        <div className="btns">
          <button onClick={() => setForm('out')}>Throw out</button>
          <button onClick={() => setForm('correct')}>Set the total</button>
        </div>
      </section>
      <section className="card">
        <h2>Recent changes</h2>
        {s && s.changes.length === 0 && <p className="muted">Nothing yet. Log a pump to start.</p>}
        <ul className="list">
          {s?.changes.map((c) => (
            <li key={`${c.source}-${c.id}`}>
              <div>
                <strong className={c.delta_ml > 0 ? 'plus' : 'minus'}>
                  {c.delta_ml > 0 ? '+' : '−'}
                  {volume(Math.abs(c.delta_ml), unit)}
                </strong>{' '}
                {c.source === 'pump' ? 'Pumped' : c.source === 'bottle' ? `Bottle${name(c.child_id) ? ` for ${name(c.child_id)}` : ''}` : c.reason}
                <div className="muted small">
                  {when(c.at)} · {volume(c.level_ml, unit)} after
                </div>
              </div>
              {c.source === 'adjustment' && (
                <button onClick={() => undo.mutate(c.id)} disabled={undo.isPending} aria-label={`Remove adjustment: ${c.reason}`}>
                  Remove
                </button>
              )}
            </li>
          ))}
        </ul>
      </section>
      <Sheet open={form !== null} onClose={() => setForm(null)} title={form === 'out' ? 'Throw out milk' : 'Set the total'}>
        {form && s && <AdjustForm mode={form} totalMl={Number(s.total_ml)} onDone={() => setForm(null)} />}
      </Sheet>
    </main>
  )
}

function AdjustForm({ mode, totalMl, onDone }: { mode: 'out' | 'correct'; totalMl: number; onDone: () => void }) {
  const unit = useVolumeUnit()
  const qc = useQueryClient()
  const [amount, setAmount] = useState('')
  const [reason, setReason] = useState(mode === 'out' ? 'Thrown out' : 'Counted what’s there')
  const n = Number(amount.replace(',', '.'))
  const ml = amount.trim() === '' || !Number.isFinite(n) || n < 0 ? null : toMl(n, unit)
  const delta = ml == null ? null : mode === 'out' ? -ml : ml - totalMl
  const toast = useToast()
  const save = useMutation({
    mutationFn: () => send<{ id: string }>('POST', '/api/v1/milk-stash/adjust', { id: crypto.randomUUID(), delta_ml: delta, reason: reason.trim() }),
    onSuccess: (a) => {
      invalidateRecords(qc)
      onDone()
      toast({
        message: 'Stash updated',
        actions: [
          {
            label: 'Undo',
            run: () =>
              void send('DELETE', `/api/v1/milk-stash/adjustments/${a.id}`)
                .then(() => invalidateRecords(qc))
                .catch((e: unknown) => toast({ message: `Couldn’t undo: ${describe(e)}` })),
          },
        ],
      })
    },
  })
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        if (delta) save.mutate()
      }}
    >
      <label>
        {mode === 'out' ? `Amount thrown out (${unit})` : `What’s really there (${unit})`}
        <input inputMode="decimal" required value={amount} onChange={(e) => setAmount(e.target.value)} />
      </label>
      {mode === 'correct' && delta != null && (
        <p className="muted small">
          {delta === 0 ? 'That matches the stash already.' : `${delta > 0 ? 'Adds' : 'Takes off'} ${volume(Math.abs(delta), unit)}.`}
        </p>
      )}
      <label>
        Reason
        <input required maxLength={200} value={reason} onChange={(e) => setReason(e.target.value)} />
      </label>
      {save.isError && <p className="error">{describe(save.error)}</p>}
      <button type="submit" className="primary" disabled={!delta || !reason.trim() || save.isPending}>
        Save
      </button>
    </form>
  )
}
