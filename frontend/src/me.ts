import { useQuery } from '@tanstack/react-query'
import { api, ApiError, call, type User } from './api'

export const meKey = ['me'] as const

/** The signed-in user; `null` when signed out. */
export function useMe() {
  return useQuery({
    queryKey: meKey,
    queryFn: async (): Promise<User | null> => {
      try {
        return await call(api.GET('/api/v1/auth/me'))
      } catch (e) {
        if (e instanceof ApiError && e.status === 401) return null
        throw e
      }
    },
    staleTime: 60_000,
  })
}
