import type { ReactNode } from 'react'
import { Navigate, useLocation } from 'react-router'
import type { User } from './api'
import { useMe } from './me'

export function RequireAuth({ children }: { children: (me: User) => ReactNode }) {
  const me = useMe()
  const location = useLocation()
  if (me.isPending) return <p className="center muted">Loading…</p>
  if (me.isError) return <p className="center">Can’t reach the server.</p>
  if (!me.data) return <Navigate to="/login" replace state={{ from: location.pathname }} />
  return <>{children(me.data)}</>
}
