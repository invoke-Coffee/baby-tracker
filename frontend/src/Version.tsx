import { useQuery } from '@tanstack/react-query'
import { api, call } from './api'

export function Version() {
  const v = useQuery({ queryKey: ['version'], queryFn: () => call(api.GET('/api/v1/version')), staleTime: Infinity })
  return (
    <p className="version" aria-live="polite">
      {v.data ? `v${v.data.version} · ${v.data.commit.slice(0, 7)}` : v.isError ? 'Server unreachable' : '…'}
    </p>
  )
}
