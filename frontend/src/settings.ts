import { useQuery } from '@tanstack/react-query'
import { api, call } from './api'
import type { components } from './api-types'

export type Settings = components['schemas']['Settings']

export function useSettings() {
  return useQuery({ queryKey: ['settings'], queryFn: () => call(api.GET('/api/v1/settings')), staleTime: 60_000 })
}

/** The household volume unit, `ml` until settings load. */
export function useVolumeUnit() {
  return useSettings().data?.units.volume ?? 'ml'
}
