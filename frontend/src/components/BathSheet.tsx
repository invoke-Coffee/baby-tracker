import { useState } from 'react'
import { Sheet } from './Sheet'
import { Note, When } from './Fields'

export type BathFields = { bathed_at: string; note: string }

/** "Bathed now" saves on tap; "Earlier, or add a note" opens the form. */
export function BathSheet({ open, onClose, onSave }: { open: boolean; onClose: () => void; onSave: (f: Partial<BathFields>) => void }) {
  const [details, setDetails] = useState(false)
  const close = () => {
    setDetails(false)
    onClose()
  }
  return (
    <Sheet open={open} onClose={close} title="Bath">
      {details ? (
        <BathForm
          submitLabel="Save bath"
          onSubmit={(f) => {
            onSave(f)
            close()
          }}
        />
      ) : (
        <>
          <div className="big-buttons">
            <button
              className="big"
              onClick={() => {
                onSave({})
                close()
              }}
            >
              <span aria-hidden>🛁</span>
              Bathed now
            </button>
          </div>
          <button className="link" onClick={() => setDetails(true)}>
            Earlier, or add a note
          </button>
        </>
      )}
    </Sheet>
  )
}

export function BathForm({
  initial,
  submitLabel,
  onSubmit,
  busy,
}: {
  initial?: Partial<BathFields>
  submitLabel: string
  onSubmit: (f: BathFields) => void
  busy?: boolean
}) {
  const [at, setAt] = useState(() => initial?.bathed_at ?? new Date().toISOString())
  const [note, setNote] = useState(initial?.note ?? '')
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        onSubmit({ bathed_at: at, note })
      }}
    >
      <When label="When" value={at} onChange={setAt} />
      <Note value={note} onChange={setNote} />
      <button type="submit" className="primary" disabled={busy}>
        {submitLabel}
      </button>
    </form>
  )
}
