import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { api, call, describe } from '../api'
import { describeDiaper } from '../diapers'
import { invalidateRecords } from '../sync'

export function RecentlyDeleted() {
  const qc = useQueryClient()
  const trash = useQuery({ queryKey: ['trash'], queryFn: () => call(api.GET('/api/v1/trash')) })
  const restore = useMutation({
    mutationFn: (id: string) => call(api.POST('/api/v1/diapers/{id}/restore', { params: { path: { id } } })),
    onSuccess: () => invalidateRecords(qc),
  })
  const items = trash.data ?? []
  return (
    <section className="card">
      <h2>Recently deleted</h2>
      <p className="muted small">Kept for 30 days, then removed for good.</p>
      {trash.isError && <p className="error">{describe(trash.error)}</p>}
      {items.length === 0 ? (
        <p className="muted">Nothing here.</p>
      ) : (
        <ul className="list">
          {items.map((d) => (
            <li key={d.id}>
              <div>
                <strong>{describeDiaper(d.data)}</strong>
                {d.data.note && <div className="small">{d.data.note}</div>}
                <div className="muted small">
                  {new Date(d.data.at).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' })} · deleted{' '}
                  {new Date(d.deleted_at).toLocaleDateString()}
                </div>
              </div>
              <button onClick={() => restore.mutate(d.id)} disabled={restore.isPending}>
                Restore
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
