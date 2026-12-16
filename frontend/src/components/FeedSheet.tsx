import { useState } from 'react'
import type { useActions } from '../actions'
import { sideLabel, type Side } from '../records'
import { since } from '../time'
import type { Timer } from '../timers'
import { bottleError, bottleParts, bottleStart, type BottleMilk } from '../bottle'
import type { VolumeUnit } from '../units'
import { BottleMilkFields } from './BottleMilkFields'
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
  last,
  unit,
  initial = 'breast',
  breast = true,
  bottle = true,
}: {
  open: boolean
  onClose: () => void
  actions: ReturnType<typeof useActions>
  /** A breast feed already running: the sheet joins it instead of starting another. */
  running?: Timer | null
  names?: Map<string, string>
  suggested: Side | null | undefined
  presets: number[]
  /** The child's last bottle: the bottle form starts with its milk and amounts. */
  last?: { breast_milk_ml: number; formula_ml: number } | null
  unit: VolumeUnit
  /** The tab it opens on: the kind of the child's last feed. */
  initial?: Mode
  /** Which kinds the household tracks; a running breast feed shows either way. */
  breast?: boolean
  bottle?: boolean
}) {
  // Until a tab is picked, follow `initial`, which arrives with the status.
  const [picked, setMode] = useState<Mode | null>(null)
  const tabs = (['breast', 'bottle'] as const).filter((m) => (m === 'breast' ? breast || !!running : bottle))
  const wanted = picked ?? initial
  // A switched-off kind falls back to the other tab.
  const mode: Mode = wanted === 'past' ? (breast ? 'past' : (tabs[0] ?? 'bottle')) : tabs.includes(wanted) ? wanted : (tabs[0] ?? 'bottle')
  const [startedAt, setStartedAt] = useState<string | undefined>()
  const close = () => {
    setMode(null)
    setStartedAt(undefined)
    onClose()
  }
  return (
    <Sheet open={open} onClose={close} title="Feed">
      {tabs.length > 1 && (
        <div className="segmented" role="tablist" aria-label="Feed type">
          {tabs.map((m) => (
            <button key={m} role="tab" aria-selected={mode === m} className={mode === m ? 'on' : ''} onClick={() => setMode(m)}>
              {m === 'breast' ? 'Breast' : 'Bottle'}
            </button>
          ))}
        </div>
      )}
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
            <button className="big" onClick={() => (actions.stopFeed(running.id, undefined, running.started_at), close())}>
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
      {mode === 'bottle' && <BottleForm presets={presets} last={last} unit={unit} onSave={(b) => (void actions.bottle(b), close())} />}
      {mode === 'past' && <PastFeedForm onSave={(f) => (void actions.pastFeed(f), close())} />}
    </Sheet>
  )
}

function BottleForm({
  presets,
  last,
  unit,
  onSave,
}: {
  presets: number[]
  last?: { breast_milk_ml: number; formula_ml: number } | null
  unit: VolumeUnit
  onSave: (b: { breast_milk_ml: number; formula_ml: number; leftover_ml: number | null; started_at: string; note: string }) => void
}) {
  const [milk, setMilk] = useState<BottleMilk>(() => bottleStart(last, presets))
  const [leftover, setLeftover] = useState<number | null>(null)
  const [at, setAt] = useState<string | undefined>()
  const [note, setNote] = useState('')
  const parts = bottleParts(milk)
  // The server's rules, so a bottle it would refuse isn't shown as logged and then lost.
  const problem = parts ? bottleError(parts, leftover) : null
  const bad = problem != null
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        if (!parts || bad) return
        onSave({ ...parts, leftover_ml: leftover, started_at: at ?? new Date().toISOString(), note })
      }}
    >
      <BottleMilkFields value={milk} onChange={setMilk} unit={unit} name="milk" presets={presets} />
      <TimePicks label="When" value={at} onChange={setAt} />
      <Volume label="Left over" ml={leftover} unit={unit} onChange={setLeftover} />
      {problem && <p className="error">{problem}</p>}
      <Note value={note} onChange={setNote} />
      <button type="submit" className="primary" disabled={!parts || bad}>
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
