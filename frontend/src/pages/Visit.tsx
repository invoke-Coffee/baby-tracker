import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { Link, useParams } from 'react-router'
import { useActions } from '../actions'
import { api, call, describe } from '../api'
import { useChild } from '../child'
import { EditRecord } from '../components/EditRecord'
import { MeasurementSheet } from '../components/MeasurementSheet'
import { Sheet } from '../components/Sheet'
import { TestResultForm } from '../components/VisitForms'
import { DocumentForm, DocumentList } from '../components/Documents'
import { useResultActions } from '../visits'
import { describeMeasurement, describeTestResult, type Entry } from '../records'
import { useFmt, useTestTypes } from '../settings'

const time = (iso: string) => new Date(iso).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })

/** A visit: its details and everything recorded at it. */
export default function Visit() {
  const { id } = useParams()
  const { child } = useChild()
  const fmt = useFmt(child?.id)
  const types = useTestTypes().current.data ?? []
  const actions = useActions(child?.id, fmt.unit, fmt.temp)
  const results = useResultActions(child?.id)
  const [sheet, setSheet] = useState<null | 'measure' | 'test' | 'doc'>(null)
  const [editing, setEditing] = useState<Entry | null>(null)
  const visit = useQuery({ queryKey: ['visit', id], enabled: !!id, queryFn: () => call(api.GET('/api/v1/appointments/{id}', { params: { path: { id: id! } } })) })
  const v = visit.data
  if (visit.isError) return <p className="center error">{describe(visit.error)}</p>
  if (!v || !child) return <p className="center muted">Loading…</p>
  const a = v.appointment
  const when = new Date(a.visited_at).toLocaleString([], { dateStyle: 'full', timeStyle: 'short' })
  return (
    <main className="page">
      <Link to="/health" className="back">
        ← Health
      </Link>
      <div className="row-between">
        <h1>{a.reason || 'Visit'}</h1>
        <button onClick={() => setEditing({ type: 'appointment', id: a.id, at: a.visited_at, data: a })}>Edit</button>
      </div>
      {a.deleted_at && <p className="notice">This visit is deleted. Restore it from Settings → Recently deleted.</p>}
      <p className="muted">
        {when}
        {a.provider && ` · ${a.provider}`}
      </p>
      {a.notes && <p className="notes">{a.notes}</p>}

      <section className="card">
        <div className="row-between">
          <h2>Measurements</h2>
          <button onClick={() => setSheet('measure')}>Add</button>
        </div>
        {v.measurements.length === 0 ? (
          <p className="muted">None from this visit.</p>
        ) : (
          <ul className="entries">
            {v.measurements.map((m) => (
              <li key={m.id}>
                <button className="entry" onClick={() => setEditing({ type: 'measurement', id: m.id, at: m.measured_at, data: m })}>
                  <span className="when">{time(m.measured_at)}</span>
                  <span className="what">{describeMeasurement(m, fmt)}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="card">
        <div className="row-between">
          <h2>Test results</h2>
          <button onClick={() => setSheet('test')}>Add</button>
        </div>
        {v.test_results.length === 0 ? (
          <p className="muted">None from this visit.</p>
        ) : (
          <ul className="entries">
            {v.test_results.map((r) => (
              <li key={r.id}>
                <button className="entry" onClick={() => setEditing({ type: 'test_result', id: r.id, at: r.taken_at, data: r })}>
                  <span className="when">{time(r.taken_at)}</span>
                  <span className="what">{describeTestResult(r, fmt)}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="card">
        <div className="row-between">
          <h2>Documents</h2>
          <button onClick={() => setSheet('doc')}>Add</button>
        </div>
        {v.documents.length === 0 ? (
          <p className="muted">None from this visit.</p>
        ) : (
          <DocumentList docs={v.documents} onEdit={(d) => setEditing({ type: 'document', id: d.id, at: d.dated_at, data: d })} />
        )}
      </section>

      <Sheet open={sheet === 'doc'} onClose={() => setSheet(null)} title="Add document">
        {sheet === 'doc' && <DocumentForm childId={child.id} appointmentId={a.id} onDone={() => setSheet(null)} />}
      </Sheet>
      <MeasurementSheet
        open={sheet === 'measure'}
        onClose={() => setSheet(null)}
        initial={{ measured_at: a.visited_at, source: 'doctor' }}
        weightUnit={fmt.weight}
        lengthUnit={fmt.length}
        onSave={(m) => void actions.measurements(m.values, { measured_at: m.measured_at, source: 'doctor', note: m.note, appointment_id: a.id })}
      />
      <Sheet open={sheet === 'test'} onClose={() => setSheet(null)} title="Add test result">
        {sheet === 'test' && (
          <TestResultForm
            types={types}
            appointmentId={a.id}
            submitLabel="Save"
            busy={results.create.isPending}
            onSubmit={(f) => results.create.mutate({ ...f, taken_at: f.taken_at }, { onSuccess: () => setSheet(null) })}
          />
        )}
        {results.create.isError && <p className="error">{describe(results.create.error)}</p>}
      </Sheet>
      {editing && <EditRecord entry={editing} fmt={fmt} onClose={() => setEditing(null)} />}
    </main>
  )
}
