import { useState } from 'react'
import type { useActions } from '../actions'
import { Note, When } from './Fields'
import { Sheet } from './Sheet'

export function PastSleepSheet({ open, onClose, actions }: { open: boolean; onClose: () => void; actions: ReturnType<typeof useActions> }) {
  const [start, setStart] = useState(() => new Date(Date.now() - 90 * 60_000).toISOString())
  const [end, setEnd] = useState(() => new Date(Date.now() - 10 * 60_000).toISOString())
  const [note, setNote] = useState('')
  return (
    <Sheet open={open} onClose={onClose} title="Add past sleep">
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault()
          if (end < start) return
          void actions.pastSleep({ started_at: start, ended_at: end, note })
          onClose()
        }}
      >
        <When label="Fell asleep" value={start} onChange={setStart} />
        <When label="Woke up" value={end} onChange={setEnd} />
        {end < start && <p className="error">Waking is before falling asleep.</p>}
        <Note value={note} onChange={setNote} />
        <button type="submit" className="primary" disabled={end < start}>
          Save sleep
        </button>
      </form>
    </Sheet>
  )
}
