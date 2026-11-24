import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { api, ApiError, call, describe } from '../api'
import { useChild } from '../child'
import { DiaperForm, type DiaperFields } from '../components/DiaperSheet'
import { Sheet } from '../components/Sheet'
import { describeDiaper, type Diaper, type Kind } from '../diapers'
import { invalidateRecords, useOutbox } from '../sync'
import { clock, dayKey, dayLabel } from '../time'
import { useToast } from '../toast-context'

type Row = { id: string; at: string; diaper: Diaper | null; pending?: { kind: Kind } }

export default function Timeline() {
  const { child } = useChild()
  const users = useQuery({ queryKey: ['users'], queryFn: () => call(api.GET('/api/v1/users')) })
  const names = new Map((users.data ?? []).map((u) => [u.id, u.display_name]))
  const pages = useInfiniteQuery({
    queryKey: ['timeline', child?.id],
    enabled: !!child,
    initialPageParam: undefined as string | undefined,
    queryFn: ({ pageParam }) =>
      call(
        api.GET('/api/v1/children/{id}/timeline', {
          params: { path: { id: child!.id }, query: { limit: 50, cursor: pageParam } },
        }),
      ),
    getNextPageParam: (last) => last.next_cursor ?? undefined,
  })
  const queued = useOutbox().pending
  const [editing, setEditing] = useState<Diaper | null>(null)

  if (!child) return <p className="center muted">No child yet.</p>
  const rows: Row[] = [
    ...queued
      .filter((q) => q.body.child_id === child.id)
      .map((q) => ({ id: q.id, at: q.body.at as string, diaper: null, pending: { kind: q.body.kind as Kind } })),
    ...(pages.data?.pages ?? []).flatMap((p) => p.items.map((e) => ({ id: e.id, at: e.at, diaper: e.data }))),
  ].sort((a, b) => b.at.localeCompare(a.at))

  const days: { key: string; label: string; rows: Row[] }[] = []
  for (const r of rows) {
    const key = dayKey(r.at)
    if (days.at(-1)?.key !== key) days.push({ key, label: dayLabel(r.at), rows: [] })
    days.at(-1)!.rows.push(r)
  }

  return (
    <main className="page">
      <h1>Timeline</h1>
      {pages.isError && <p className="error">{describe(pages.error)}</p>}
      {rows.length === 0 && !pages.isPending && <p className="muted">Nothing logged yet.</p>}
      {days.map((d) => (
        <section key={d.key}>
          <h2 className="day">{d.label}</h2>
          <ul className="entries">
            {d.rows.map((r) => (
              <li key={r.id}>
                <button className="entry" disabled={!r.diaper} onClick={() => r.diaper && setEditing(r.diaper)}>
                  <span className="when">{clock(r.at)}</span>
                  <span className="what">
                    {describeDiaper(r.diaper ?? { kind: r.pending!.kind, color: null, consistency: null })}
                    {r.diaper?.note && <span className="muted small"> · {r.diaper.note}</span>}
                  </span>
                  <span className="who muted small">
                    {r.pending ? 'waiting to send' : names.get(r.diaper!.created_by) ?? ''}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      ))}
      {pages.hasNextPage && (
        <button onClick={() => pages.fetchNextPage()} disabled={pages.isFetchingNextPage}>
          Show older
        </button>
      )}
      {editing && <EditDiaper diaper={editing} onClose={() => setEditing(null)} />}
    </main>
  )
}

function EditDiaper({ diaper, onClose }: { diaper: Diaper; onClose: () => void }) {
  const qc = useQueryClient()
  const toast = useToast()
  const [current, setCurrent] = useState(diaper)
  const [conflict, setConflict] = useState(false)
  const done = () => {
    invalidateRecords(qc)
    onClose()
  }
  const save = useMutation({
    mutationFn: (f: DiaperFields) =>
      call(
        api.PATCH('/api/v1/diapers/{id}', {
          params: { path: { id: current.id } },
          body: { updated_at: current.updated_at, kind: f.kind, at: f.at, color: f.color, consistency: f.consistency, note: f.note.trim() || null },
        }),
      ),
    onSuccess: done,
    onError: (e) => {
      if (e instanceof ApiError && e.code === 'edit_conflict') {
        setCurrent(e.details.current as Diaper)
        setConflict(true)
      }
    },
  })
  const remove = useMutation({
    mutationFn: () => call(api.DELETE('/api/v1/diapers/{id}', { params: { path: { id: current.id } } })),
    onSuccess: () => {
      done()
      toast({
        message: 'Diaper deleted',
        action: {
          label: 'Undo',
          run: () => void call(api.POST('/api/v1/diapers/{id}/restore', { params: { path: { id: current.id } } })).then(() => invalidateRecords(qc)),
        },
      })
    },
  })
  return (
    <Sheet open onClose={onClose} title="Edit diaper">
      {conflict && <p className="notice">Someone changed this on another phone. This is the latest version; edit it again if needed.</p>}
      <DiaperForm
        key={current.updated_at}
        initial={{ ...current, note: current.note ?? '' }}
        submitLabel="Save changes"
        busy={save.isPending}
        onSubmit={(f) => save.mutate(f)}
      />
      {save.isError && !conflict && <p className="error">{describe(save.error)}</p>}
      <button className="danger" onClick={() => remove.mutate()} disabled={remove.isPending}>
        Delete
      </button>
    </Sheet>
  )
}
