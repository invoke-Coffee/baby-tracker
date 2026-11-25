import { useQuery } from '@tanstack/react-query'
import { api, call } from './api'

/** How this server lets people sign in (password always; passkeys when APP_ORIGIN allows). */
export const useAuthMethods = () => useQuery({ queryKey: ['auth-methods'], queryFn: () => call(api.GET('/api/v1/auth/methods')), staleTime: Infinity })
