import { useQuery } from '@tanstack/react-query'
import { useEffect, useState } from 'react'
import { api, call } from '../api'
import { describeDiaper, type Kind } from '../diapers'
import { useOutbox } from '../sync'
import { since } from '../time'

/** Re-render every 30 s so "x min ago" stays true. */
function useNow() {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 30_000)
    return () => clearInterval(t)
  }, [])
  return now
}

export function StatusStrip({ childId }: { childId: string }) {
  const now = useNow()
  const status = useQuery({
    queryKey: ['status', childId],
    queryFn: () => call(api.GET('/api/v1/children/{id}/status', { params: { path: { id: childId } } })),
  })
  // A queued tap counts as the last diaper until it's sent.
  const queued = useOutbox()
    .pending.filter((q) => q.path === '/api/v1/diapers' && q.body.child_id === childId)
    .map((q) => q.body as { at: string; kind: Kind })
    .sort((a, b) => b.at.localeCompare(a.at))[0]
  const server = status.data?.last_diaper
  const last = queued && (!server || queued.at > server.at) ? { ...queued, color: null, consistency: null, pending: true } : server && { ...server, pending: false }
  return (
    <section className="strip" aria-label="Status">
      <div className="stat">
        <span className="label">Last diaper</span>
        {last ? (
          <>
            <strong>{since(last.at, now)}{since(last.at, now) === 'just now' ? '' : ' ago'}</strong>
            <span className="muted small">
              {describeDiaper(last)}
              {last.pending && ' · waiting to send'}
            </span>
          </>
        ) : (
          <strong className="muted">{status.isPending ? '…' : 'None yet'}</strong>
        )}
      </div>
    </section>
  )
}
