import { useState } from 'react'
import type { useActions } from '../actions'
import { sideLabel, type Side } from '../records'
import { since } from '../time'
import type { Timer } from '../timers'
import { volume, type VolumeUnit } from '../units'
import { Note, Volume, When } from './Fields'
import { Sheet } from './Sheet'
import { TimePicks } from './TimePicks'

type Mode = 'breast' | 'bottle' | 'past'

export function FeedSheet({
  open,
  onClose,
  actions,
  running,
  names,
  suggested,
  presets,
  unit,
  initial = 'breast',
}: {
  open: boolean
  onClose: () => void
  actions: ReturnType<typeof useActions>
  /** A breast feed already running: the sheet joins it instead of starting another. */
  running?: Timer | null
  names?: Map<string, string>
  suggested: Side | null | undefined
  presets: number[]
  unit: VolumeUnit
  initial?: Mode
}) {
  const [mode, setMode] = useState<Mode>(initial)
  const [startedAt, setStartedAt] = useState<string | undefined>()
  const close = () => {
    setMode(initial)
    setStartedAt(undefined)
    onClose()
  }
  return (
    <Sheet open={open} onClose={close} title="Feed">
      <div className="segmented" role="tablist" aria-label="Feed type">
        {(['breast', 'bottle'] as const).map((m) => (
          <button key={m} role="tab" aria-selected={mode === m} className={mode === m ? 'on' : ''} onClick={() => setMode(m)}>
            {m === 'breast' ? 'Breast' : 'Bottle'}
          </button>
        ))}
      </div>
      {mode === 'breast' && running && (
        <div className="stack">
          <p>
            A feed is running{running.side ? ` on the ${running.side} side` : ' (paused)'}, started{' '}
            {since(running.started_at) === 'just now' ? 'just now' : `${since(running.started_at)} ago`}
            {running.started_by && names?.get(running.started_by) ? ` by ${names.get(running.started_by)}` : ''}.
          </p>
          <div className="big-buttons two">
            {running.side ? (
              <button className="big" disabled={running.pending} onClick={() => (actions.switchFeed(running.id), close())}>
                Switch to {sideLabel(running.side === 'left' ? 'right' : 'left')}
              </button>
            ) : (
              <button className="big" disabled={running.pending} onClick={() => (actions.resumeFeed(running.id, 'left'), close())}>
                Resume
              </button>
            )}
            <button className="big" onClick={() => (actions.stopFeed(running.id), close())}>
              Stop feed
            </button>
          </div>
        </div>
      )}
      {mode === 'breast' && !running && (
        <>
          <TimePicks label="Started" value={startedAt} onChange={setStartedAt} />
          <div className="big-buttons two">
            {(['left', 'right'] as const).map((s) => (
              <button
                key={s}
                className={suggested === s ? 'big suggested' : 'big'}
                onClick={() => {
                  void actions.startFeed(s, startedAt)
                  close()
                }}
              >
                {sideLabel(s)}
                {suggested === s && <span className="small">suggested</span>}
              </button>
            ))}
          </div>
          <button className="link" onClick={() => setMode('past')}>
            Log a past feed
          </button>
        </>
      )}
      {mode === 'bottle' && <BottleForm presets={presets} unit={unit} onSave={(b) => (void actions.bottle(b), close())} />}
      {mode === 'past' && <PastFeedForm onSave={(f) => (void actions.pastFeed(f), close())} />}
    </Sheet>
  )
}

function BottleForm({
  presets,
  unit,
  onSave,
}: {
  presets: number[]
  unit: VolumeUnit
  onSave: (b: { amount_ml: number; leftover_ml: number | null; milk_type: 'breast_milk' | 'formula'; started_at: string; note: string }) => void
}) {
  const [amount, setAmount] = useState<number | null>(presets[0] ?? null)
  const [leftover, setLeftover] = useState<number | null>(null)
  const [milk, setMilk] = useState<'breast_milk' | 'formula'>('breast_milk')
  const [at, setAt] = useState<string | undefined>()
  const [note, setNote] = useState('')
  const bad = leftover != null && amount != null && leftover > amount
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        if (!amount || bad) return
        onSave({ amount_ml: amount, leftover_ml: leftover, milk_type: milk, started_at: at ?? new Date().toISOString(), note })
      }}
    >
      {presets.length > 0 && (
        <fieldset className="chips" aria-label="Recent amounts">
          {presets.map((p) => (
            <label key={p} className={amount === p ? 'chip on' : 'chip'}>
              <input type="radio" name="preset" checked={amount === p} onChange={() => setAmount(p)} />
              {volume(p, unit)}
            </label>
          ))}
        </fieldset>
      )}
      <Volume label="Amount prepared" ml={amount} unit={unit} onChange={setAmount} required />
      <fieldset className="chips" aria-label="Milk">
        {(['breast_milk', 'formula'] as const).map((m) => (
          <label key={m} className={milk === m ? 'chip on' : 'chip'}>
            <input type="radio" name="milk" checked={milk === m} onChange={() => setMilk(m)} />
            {m === 'formula' ? 'Formula' : 'Breast milk'}
          </label>
        ))}
      </fieldset>
      <TimePicks label="When" value={at} onChange={setAt} />
      <Volume label="Left over" ml={leftover} unit={unit} onChange={setLeftover} />
      {bad && <p className="error">Left over can’t be more than was prepared.</p>}
      <Note value={note} onChange={setNote} />
      <button type="submit" className="primary" disabled={!amount || bad}>
        Save bottle
      </button>
    </form>
  )
}

function PastFeedForm({ onSave }: { onSave: (f: { started_at: string; ended_at: string; side: Side | null; note: string }) => void }) {
  const [start, setStart] = useState(() => new Date(Date.now() - 30 * 60_000).toISOString())
  const [end, setEnd] = useState(() => new Date(Date.now() - 10 * 60_000).toISOString())
  const [side, setSide] = useState<Side | null>(null)
  const [note, setNote] = useState('')
  const bad = end < start
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        if (!bad) onSave({ started_at: start, ended_at: end, side, note })
      }}
    >
      <h3>Past breast feed</h3>
      <When label="Started" value={start} onChange={setStart} />
      <When label="Ended" value={end} onChange={setEnd} />
      {bad && <p className="error">The end is before the start.</p>}
      <fieldset className="chips" aria-label="Side">
        {([null, 'left', 'right'] as const).map((s) => (
          <label key={s ?? 'none'} className={side === s ? 'chip on' : 'chip'}>
            <input type="radio" name="past-side" checked={side === s} onChange={() => setSide(s)} />
            {s ? sideLabel(s) : 'Not noted'}
          </label>
        ))}
      </fieldset>
      <Note value={note} onChange={setNote} />
      <button type="submit" className="primary" disabled={bad}>
        Save feed
      </button>
    </form>
  )
}
