import { useQuery } from '@tanstack/react-query'
import { api, call } from './api'

/** User id to display name, for "started by" and the timeline. */
export function useNames(): Map<string, string> {
  const users = useQuery({ queryKey: ['users'], queryFn: () => call(api.GET('/api/v1/users')), staleTime: 5 * 60_000 })
  return new Map((users.data ?? []).map((u) => [u.id, u.display_name]))
}
