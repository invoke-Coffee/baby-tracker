import { useState } from 'react'
import { Link } from 'react-router'
import type { useActions } from '../actions'
import { volume, type VolumeUnit } from '../units'
import { Note, Volume, When } from './Fields'
import { Sheet } from './Sheet'
import { TimePicks } from './TimePicks'

type Amounts = { left_ml: number | null; right_ml: number | null; total_ml: number | null }

/** A pump being stopped: `ended_at` when it ended earlier than now. */
export type Stopping = { id: string; started_at: string; ended_at?: string }

/** Start a pump, stop one (`stopping`) with amounts, or log a past one. */
export function PumpSheet({
  open,
  onClose,
  actions,
  unit,
  stopping,
  stashMl,
}: {
  open: boolean
  onClose: () => void
  actions: ReturnType<typeof useActions>
  unit: VolumeUnit
  stopping: Stopping | null
  /** The milk stash, when the feature is on. */
  stashMl?: number
}) {
  const [past, setPast] = useState(false)
  const [startedAt, setStartedAt] = useState<string | undefined>()
  const close = () => {
    setPast(false)
    setStartedAt(undefined)
    onClose()
  }
  return (
    <Sheet open={open} onClose={close} title={stopping ? 'Stop pumping' : 'Pump'}>
      {stopping ? (
        <AmountsForm
          unit={unit}
          submit="Stop and save"
          onSave={(a) => {
            void actions.stopPump(stopping.id, a, stopping.ended_at, stopping.started_at)
            close()
          }}
        />
      ) : past ? (
        <PastPump unit={unit} onSave={(p) => (void actions.pastPump(p), close())} />
      ) : (
        <>
          <TimePicks label="Started" value={startedAt} onChange={setStartedAt} />
          <button
            className="primary big-wide"
            onClick={() => {
              void actions.startPump(startedAt)
              close()
            }}
          >
            Start pumping
          </button>
          <button className="link" onClick={() => setPast(true)}>
            Log a past pump
          </button>
          {stashMl != null && (
            <Link to="/stash" className="stash-link" onClick={close}>
              Milk stash: {volume(stashMl, unit)}
            </Link>
          )}
        </>
      )}
    </Sheet>
  )
}

function AmountsForm({ unit, submit, onSave, children }: { unit: VolumeUnit; submit: string; onSave: (a: Amounts) => void; children?: React.ReactNode }) {
  const [total, setTotal] = useState(false)
  const [a, setA] = useState<Amounts>({ left_ml: null, right_ml: null, total_ml: null })
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        onSave(total ? { left_ml: null, right_ml: null, total_ml: a.total_ml } : { ...a, total_ml: null })
      }}
    >
      {children}
      <div className="segmented" role="tablist" aria-label="Amounts">
        <button type="button" role="tab" aria-selected={!total} className={!total ? 'on' : ''} onClick={() => setTotal(false)}>
          Each side
        </button>
        <button type="button" role="tab" aria-selected={total} className={total ? 'on' : ''} onClick={() => setTotal(true)}>
          Total
        </button>
      </div>
      {total ? (
        <Volume label="Total" ml={a.total_ml} unit={unit} onChange={(v) => setA({ ...a, total_ml: v })} />
      ) : (
        <div className="row-fields even">
          <Volume label="Left" ml={a.left_ml} unit={unit} onChange={(v) => setA({ ...a, left_ml: v })} />
          <Volume label="Right" ml={a.right_ml} unit={unit} onChange={(v) => setA({ ...a, right_ml: v })} />
        </div>
      )}
      <button type="submit" className="primary">
        {submit}
      </button>
    </form>
  )
}

function PastPump({ unit, onSave }: { unit: VolumeUnit; onSave: (p: Amounts & { started_at: string; ended_at: string; note: string }) => void }) {
  const [start, setStart] = useState(() => new Date(Date.now() - 30 * 60_000).toISOString())
  const [end, setEnd] = useState(() => new Date(Date.now() - 10 * 60_000).toISOString())
  const [note, setNote] = useState('')
  return (
    <AmountsForm unit={unit} submit="Save pump" onSave={(a) => end >= start && onSave({ ...a, started_at: start, ended_at: end, note })}>
      <h3>Past pump</h3>
      <When label="Started" value={start} onChange={setStart} />
      <When label="Ended" value={end} onChange={setEnd} />
      {end < start && <p className="error">The end is before the start.</p>}
      <Note value={note} onChange={setNote} />
    </AmountsForm>
  )
}
