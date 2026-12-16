import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { ApiError, describe, send } from '../api'
import { bottleError, bottleMilk, bottleParts } from '../bottle'
import { BottleMilkFields } from './BottleMilkFields'
import { DiaperForm, type DiaperFields } from './DiaperSheet'
import type { Diaper } from '../diapers'
import { basePath, describeEntry, MEASURES, sideMinutes, type Appointment, type Dose, type Entry, type Feed, type Fmt, type Measurement, type Pump, type Sleep, type Temperature, type Bath, type TestResult, type Document } from '../records'
import { invalidateRecords } from '../sync'
import { useToast } from '../toast-context'
import type { VolumeUnit } from '../units'
import { Note, Volume, When } from './Fields'
import { inRange } from '../growth'
import { LengthInput, SourcePick, WeightInput } from './MeasurementSheet'
import { TemperatureForm } from './MedsSheet'
import { BathForm } from './BathSheet'
import { AppointmentForm, TestResultForm } from './VisitForms'
import { DocumentEditForm } from './Documents'
import { Sheet } from './Sheet'

const TITLE = { stash_adjustment: 'Milk stash change', diaper: 'Edit diaper', feed: 'Edit feed', sleep: 'Edit sleep', pump: 'Edit pump', dose: 'Edit dose', temperature: 'Edit temperature', bath: 'Edit bath', measurement: 'Edit measurement', appointment: 'Edit visit', test_result: 'Edit test result', document: 'Edit document' } as const
const NAME = { stash_adjustment: 'Stash change', diaper: 'Diaper', feed: 'Feed', sleep: 'Sleep', pump: 'Pump', dose: 'Dose', temperature: 'Temperature', bath: 'Bath', measurement: 'Measurement', appointment: 'Visit', test_result: 'Test result', document: 'Document' } as const

/** Edit or delete any timeline entry, with conflict handling and undo. */
export function EditRecord({ entry, onClose, fmt }: { entry: Entry; onClose: () => void; fmt: Fmt }) {
  const unit = fmt.unit
  const qc = useQueryClient()
  const toast = useToast()
  const [current, setCurrent] = useState(entry.data)
  const [conflict, setConflict] = useState(false)
  const base = `${basePath(entry)}/${entry.id}`
  const done = () => {
    invalidateRecords(qc)
    onClose()
  }
  const save = useMutation({
    mutationFn: (changes: Record<string, unknown>) => send('PATCH', base, { updated_at: current.updated_at, ...changes }),
    onSuccess: done,
    onError: (e) => {
      if (e instanceof ApiError && e.code === 'edit_conflict') {
        setCurrent(e.details.current as typeof current)
        setConflict(true)
      }
    },
  })
  const remove = useMutation({
    mutationFn: () => send('DELETE', base),
    onSuccess: () => {
      done()
      toast({
        message: `${NAME[entry.type]} deleted`,
        actions: [
          {
            label: 'Undo',
            run: () =>
              void send('POST', `${base}/restore`)
                .then(() => invalidateRecords(qc))
                .catch((e: unknown) => toast({ message: `Couldn’t undo: ${describe(e)}` })),
          },
        ],
      })
    },
  })
  const busy = save.isPending
  return (
    <Sheet open onClose={onClose} title={TITLE[entry.type]}>
      {conflict && <p className="notice">Someone changed this on another phone. This is the latest version; edit it again if needed.</p>}
      <div key={current.updated_at}>
        {entry.type === 'stash_adjustment' && <p>{describeEntry(entry, fmt)}</p>}
        {entry.type === 'diaper' && (
          <DiaperForm
            initial={{ ...(current as Diaper), note: (current as Diaper).note ?? '' }}
            submitLabel="Save changes"
            busy={busy}
            onSubmit={(f: DiaperFields) =>
              save.mutate({ kind: f.kind, at: f.at, color: f.color, consistency: f.consistency, note: f.note.trim() || null })
            }
          />
        )}
        {entry.type === 'feed' && <FeedForm feed={current as Feed} unit={unit} busy={busy} onSave={save.mutate} />}
        {entry.type === 'sleep' && <SleepForm sleep={current as Sleep} busy={busy} onSave={save.mutate} />}
        {entry.type === 'pump' && <PumpForm pump={current as Pump} unit={unit} busy={busy} onSave={save.mutate} />}
        {entry.type === 'measurement' && <MeasurementForm m={current as Measurement} fmt={fmt} busy={busy} onSave={save.mutate} />}
        {entry.type === 'document' && <DocumentEditForm initial={current as Document} busy={busy} onSubmit={(f) => save.mutate(f)} />}
        {entry.type === 'appointment' && (
          <AppointmentForm
            initial={current as Appointment}
            submitLabel="Save changes"
            busy={busy}
            onSubmit={(f) => save.mutate({ visited_at: f.visited_at, provider: f.provider || null, reason: f.reason || null, notes: f.notes || null })}
          />
        )}
        {entry.type === 'test_result' && (
          <TestResultForm
            types={[...fmt.tests.values()]}
            initial={current as TestResult}
            submitLabel="Save changes"
            busy={busy}
            onSubmit={(f) => {
              // Unchanged method and values aren't sent: the test type may have
              // changed since, and the server would check them again.
              const r = current as TestResult
              const c: Record<string, unknown> = { taken_at: f.taken_at, note: f.note }
              if (f.method !== (r.method ?? null)) c.method = f.method
              if (f.values) c.values = f.values
              save.mutate(c)
            }}
          />
        )}
        {entry.type === 'dose' && <DoseForm dose={current as Dose} fmt={fmt} busy={busy} onSave={save.mutate} />}
        {entry.type === 'bath' && (
          <BathForm
            initial={{ bathed_at: (current as Bath).bathed_at, note: (current as Bath).note ?? '' }}
            submitLabel="Save changes"
            busy={busy}
            onSubmit={(b) => save.mutate({ bathed_at: b.bathed_at, note: b.note.trim() || null })}
          />
        )}
        {entry.type === 'temperature' && (
          <TemperatureForm
            unit={fmt.temp}
            initial={{ ...(current as Temperature), note: (current as Temperature).note ?? '' }}
            submitLabel="Save changes"
            busy={busy}
            onSubmit={(t) => save.mutate({ ...t, note: t.note.trim() || null })}
          />
        )}
      </div>
      {save.isError && !conflict && <p className="error">{describe(save.error)}</p>}
      <button className="danger" onClick={() => remove.mutate()} disabled={remove.isPending}>
        Delete
      </button>
    </Sheet>
  )
}

type Save = (changes: Record<string, unknown>) => void

function Times({ start, end, setStart, setEnd, running }: { start: string; end: string | null; setStart: (s: string) => void; setEnd: (s: string) => void; running: boolean }) {
  return (
    <>
      <When label="Started" value={start} onChange={setStart} />
      {running ? <p className="muted small">Still running: stop it from the home screen.</p> : <When label="Ended" value={end ?? start} onChange={setEnd} />}
      {end && end < start && <p className="error">The end is before the start.</p>}
    </>
  )
}

function FeedForm({ feed, unit, busy, onSave }: { feed: Feed; unit: VolumeUnit; busy: boolean; onSave: Save }) {
  const [start, setStart] = useState(feed.started_at)
  const [end, setEnd] = useState(feed.ended_at ?? null)
  const [milk, setMilk] = useState(() => bottleMilk(feed))
  const [leftover, setLeftover] = useState<number | null>(feed.leftover_ml ?? null)
  const parts = bottleParts(milk)
  const [note, setNote] = useState(feed.note ?? '')
  const bottle = feed.kind === 'bottle'
  const problem = bottle ? (parts ? bottleError(parts, leftover) : 'Give an amount.') : null
  const bad = (!!end && end < start) || problem != null
  const m = sideMinutes(feed.segments)
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        if (bad) return
        const c: Record<string, unknown> = { note: note.trim() || null }
        if (start !== feed.started_at) c.started_at = start
        if (bottle) Object.assign(c, { ...parts, leftover_ml: leftover })
        else if (end && end !== feed.ended_at) c.ended_at = end
        onSave(c)
      }}
    >
      {bottle ? (
        <>
          <When label="When" value={start} onChange={setStart} />
          <BottleMilkFields value={milk} onChange={setMilk} unit={unit} name="edit-milk" />
          <Volume label="Left over" ml={leftover} unit={unit} onChange={setLeftover} />
          {problem && <p className="error">{problem}</p>}
        </>
      ) : (
        <>
          <Times start={start} end={end} setStart={setStart} setEnd={setEnd} running={!feed.ended_at} />
          {feed.segments.length > 0 && (
            <p className="muted small">
              Left {m.left} min · Right {m.right} min
            </p>
          )}
        </>
      )}
      <Note value={note} onChange={setNote} />
      <button type="submit" className="primary" disabled={busy || bad}>
        Save changes
      </button>
    </form>
  )
}

function SleepForm({ sleep, busy, onSave }: { sleep: Sleep; busy: boolean; onSave: Save }) {
  const [start, setStart] = useState(sleep.started_at)
  const [end, setEnd] = useState(sleep.ended_at ?? null)
  const [kind, setKind] = useState<'auto' | 'nap' | 'night'>(sleep.kind_overridden ? sleep.kind : 'auto')
  const [note, setNote] = useState(sleep.note ?? '')
  const bad = !!end && end < start
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        if (bad) return
        const c: Record<string, unknown> = { note: note.trim() || null, kind: kind === 'auto' ? null : kind }
        if (start !== sleep.started_at) c.started_at = start
        if (end && end !== sleep.ended_at) c.ended_at = end
        onSave(c)
      }}
    >
      <Times start={start} end={end} setStart={setStart} setEnd={setEnd} running={!sleep.ended_at} />
      <fieldset className="chips" aria-label="Kind">
        {(['auto', 'nap', 'night'] as const).map((k) => (
          <label key={k} className={kind === k ? 'chip on' : 'chip'}>
            <input type="radio" name="sleep-kind" checked={kind === k} onChange={() => setKind(k)} />
            {k === 'auto' ? `Automatic (${sleep.kind_overridden ? 'from the night window' : sleep.kind})` : k === 'nap' ? 'Nap' : 'Night'}
          </label>
        ))}
      </fieldset>
      <Note value={note} onChange={setNote} />
      <button type="submit" className="primary" disabled={busy || bad}>
        Save changes
      </button>
    </form>
  )
}

function PumpForm({ pump, unit, busy, onSave }: { pump: Pump; unit: VolumeUnit; busy: boolean; onSave: Save }) {
  const [start, setStart] = useState(pump.started_at)
  const [end, setEnd] = useState(pump.ended_at ?? null)
  const [total, setTotal] = useState(pump.total_ml != null)
  const [a, setA] = useState({ left_ml: pump.left_ml ?? null, right_ml: pump.right_ml ?? null, total_ml: pump.total_ml ?? null })
  const [note, setNote] = useState(pump.note ?? '')
  const bad = !!end && end < start
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        if (bad) return
        const c: Record<string, unknown> = {
          note: note.trim() || null,
          ...(total ? { left_ml: null, right_ml: null, total_ml: a.total_ml } : { left_ml: a.left_ml, right_ml: a.right_ml, total_ml: null }),
        }
        if (start !== pump.started_at) c.started_at = start
        if (end && end !== pump.ended_at) c.ended_at = end
        onSave(c)
      }}
    >
      <Times start={start} end={end} setStart={setStart} setEnd={setEnd} running={!pump.ended_at} />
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
      <Note value={note} onChange={setNote} />
      <button type="submit" className="primary" disabled={busy || bad}>
        Save changes
      </button>
    </form>
  )
}

function DoseForm({ dose, fmt, busy, onSave }: { dose: Dose; fmt: Fmt; busy: boolean; onSave: Save }) {
  const med = fmt.meds.get(dose.medication_id)
  const [at, setAt] = useState(dose.given_at)
  const [amount, setAmount] = useState(String(dose.dose))
  const [note, setNote] = useState(dose.note ?? '')
  const n = Number(amount.replace(',', '.'))
  const ok = Number.isFinite(n) && n > 0
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        if (!ok) return
        const c: Record<string, unknown> = { note: note.trim() || null }
        if (at !== dose.given_at) c.given_at = at
        if (n !== dose.dose) c.dose = n
        onSave(c)
      }}
    >
      <p>
        <strong>{med?.name ?? 'Medicine'}</strong>
      </p>
      <When label="Given" value={at} onChange={setAt} />
      <label>
        Dose{med ? ` (${med.dose_unit})` : ''}
        <input type="text" inputMode="decimal" required value={amount} onChange={(e) => setAmount(e.target.value)} />
      </label>
      <Note value={note} onChange={setNote} />
      <button type="submit" className="primary" disabled={busy || !ok}>
        Save changes
      </button>
    </form>
  )
}

function MeasurementForm({ m, fmt, busy, onSave }: { m: Measurement; fmt: Fmt; busy: boolean; onSave: Save }) {
  const [at, setAt] = useState(m.measured_at)
  const [value, setValue] = useState<number | null>(m.value)
  const [source, setSource] = useState(m.source)
  const [note, setNote] = useState(m.note ?? '')
  const label = MEASURES.find((x) => x.type === m.type)!.label
  const ok = value != null && inRange(m.type, value)
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        if (!ok) return
        const c: Record<string, unknown> = { note: note.trim() || null, source }
        if (at !== m.measured_at) c.measured_at = at
        if (value !== m.value) c.value = value
        onSave(c)
      }}
    >
      {m.type === 'weight_g' ? (
        <WeightInput unit={fmt.weight} g={m.value} onChange={setValue} />
      ) : (
        <LengthInput unit={fmt.length} mm={m.value} onChange={setValue} label={label} />
      )}
      {!ok && <p className="error small">That {label.toLowerCase()} looks wrong.</p>}
      <SourcePick value={source} onChange={setSource} />
      <When label="When" value={at} onChange={setAt} />
      <Note value={note} onChange={setNote} />
      <button type="submit" className="primary" disabled={busy || !ok}>
        Save changes
      </button>
    </form>
  )
}
