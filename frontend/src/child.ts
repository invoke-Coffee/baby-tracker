import { useQuery } from '@tanstack/react-query'
import { api, call } from './api'
import type { components } from './api-types'

export type Child = components['schemas']['Child']

export function useChildren() {
  return useQuery({ queryKey: ['children'], queryFn: () => call(api.GET('/api/v1/children')) })
}

/** One child for now; a picker comes with the second. */
export function useChild() {
  const children = useChildren()
  return { ...children, child: children.data?.[0] }
}
