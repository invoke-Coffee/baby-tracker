import { useState } from 'react'
import { COLORS, CONSISTENCIES, KINDS, PALE_NOTICE, RED_NOTICE, type Color, type Consistency, type Kind } from '../diapers'
import { fromLocalInput, toLocalInput } from '../time'
import { Sheet } from './Sheet'

export type DiaperFields = {
  kind: Kind
  color: Color | null
  consistency: Consistency | null
  note: string
  at: string
}

/** Wet / Dirty / Both save on tap. "Add details" opens the rest. */
export function DiaperSheet({
  open,
  onClose,
  onSave,
}: {
  open: boolean
  onClose: () => void
  onSave: (f: Partial<DiaperFields> & { kind: Kind }) => void
}) {
  const [details, setDetails] = useState(false)
  const close = () => {
    setDetails(false)
    onClose()
  }
  return (
    <Sheet open={open} onClose={close} title="Diaper">
      {details ? (
        <DiaperForm
          submitLabel="Save"
          onSubmit={(f) => {
            onSave(f)
            close()
          }}
        />
      ) : (
        <>
          <div className="big-buttons">
            {KINDS.map((k) => (
              <button
                key={k.kind}
                className="big"
                onClick={() => {
                  onSave({ kind: k.kind })
                  close()
                }}
              >
                <span aria-hidden>{k.icon}</span>
                {k.label}
              </button>
            ))}
          </div>
          <button className="link" onClick={() => setDetails(true)}>
            Add details (colour, consistency, note, time)
          </button>
        </>
      )}
    </Sheet>
  )
}

export function DiaperForm({
  initial,
  submitLabel,
  onSubmit,
  busy,
}: {
  initial?: Partial<DiaperFields>
  submitLabel: string
  onSubmit: (f: DiaperFields) => void
  busy?: boolean
}) {
  const [f, setF] = useState<DiaperFields>(() => ({
    kind: initial?.kind ?? 'wet',
    color: initial?.color ?? null,
    consistency: initial?.consistency ?? null,
    note: initial?.note ?? '',
    at: initial?.at ?? new Date().toISOString(),
  }))
  const dirty = f.kind !== 'wet'
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        onSubmit(f)
      }}
    >
      <fieldset className="chips caps" aria-label="Kind">
        {KINDS.map((k) => (
          <label key={k.kind} className={f.kind === k.kind ? 'chip on' : 'chip'}>
            <input type="radio" name="kind" checked={f.kind === k.kind} onChange={() => setF({ ...f, kind: k.kind })} />
            {k.label}
          </label>
        ))}
      </fieldset>
      {dirty && (
        <>
          <fieldset className="swatches" aria-label="Colour">
            {COLORS.map((c) => (
              <label key={c.color} className={f.color === c.color ? 'swatch on' : 'swatch'} title={c.label}>
                <input
                  type="radio"
                  name="color"
                  aria-label={c.label}
                  checked={f.color === c.color}
                  onChange={() => setF({ ...f, color: f.color === c.color ? null : c.color })}
                  onClick={() => f.color === c.color && setF({ ...f, color: null })}
                />
                <span style={{ background: c.swatch }} />
              </label>
            ))}
          </fieldset>
          {f.color === 'pale' && <p className="notice">{PALE_NOTICE}</p>}
          {f.color === 'red' && <p className="notice">{RED_NOTICE}</p>}
          <fieldset className="chips caps" aria-label="Consistency">
            {CONSISTENCIES.map((c) => (
              <label key={c} className={f.consistency === c ? 'chip on' : 'chip'}>
                <input
                  type="radio"
                  name="consistency"
                  checked={f.consistency === c}
                  onChange={() => setF({ ...f, consistency: c })}
                  onClick={() => f.consistency === c && setF({ ...f, consistency: null })}
                />
                {c}
              </label>
            ))}
          </fieldset>
        </>
      )}
      <label>
        When
        <input type="datetime-local" required value={toLocalInput(f.at)} onChange={(e) => e.target.value && setF({ ...f, at: fromLocalInput(e.target.value) })} />
      </label>
      <label>
        Note
        <textarea maxLength={1000} rows={2} value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />
      </label>
      <button type="submit" className="primary" disabled={busy}>
        {submitLabel}
      </button>
    </form>
  )
}
