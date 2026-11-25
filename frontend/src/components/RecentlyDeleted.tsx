import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { api, call, describe, send } from '../api'
import { basePath, describeEntry, entryAt, entryNote, type Deleted } from '../records'
import { useChild } from '../child'
import { useFmt } from '../settings'
import { invalidateRecords } from '../sync'

export function RecentlyDeleted() {
  const qc = useQueryClient()
  const fmt = useFmt(useChild().child?.id)
  const trash = useQuery({ queryKey: ['trash'], queryFn: () => call(api.GET('/api/v1/trash')) })
  const restore = useMutation({
    mutationFn: (d: Deleted) => send('POST', `${basePath(d)}/${d.id}/restore`),
    onSuccess: () => invalidateRecords(qc),
  })
  const items = trash.data ?? []
  return (
    <section className="card">
      <h2>Recently deleted</h2>
      <p className="muted small">Kept for 30 days, then removed for good.</p>
      {trash.isError && <p className="error">{describe(trash.error)}</p>}
      {restore.isError && <p className="error">{describe(restore.error)}</p>}
      {items.length === 0 ? (
        <p className="muted">Nothing here.</p>
      ) : (
        <ul className="list">
          {items.map((d) => (
            <li key={d.id}>
              <div>
                <strong>{describeEntry(d, fmt)}</strong>
                {entryNote(d) && <div className="small">{entryNote(d)}</div>}
                <div className="muted small">
                  {new Date(entryAt(d)).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' })} · deleted{' '}
                  {new Date(d.deleted_at).toLocaleDateString()}
                </div>
              </div>
              <button onClick={() => restore.mutate(d)} disabled={restore.isPending}>
                Restore
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
