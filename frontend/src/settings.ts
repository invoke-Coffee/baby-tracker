import { useQuery } from '@tanstack/react-query'
import { useMemo } from 'react'
import { api, call } from './api'
import type { components } from './api-types'
import type { Fmt } from './records'

export type Settings = components['schemas']['Settings']

export function useSettings() {
  return useQuery({ queryKey: ['settings'], queryFn: () => call(api.GET('/api/v1/settings')), staleTime: 60_000 })
}

export type Features = Settings['features']

/** Everything on until settings load, so nothing flickers away on a cold start. */
const ALL_ON: Features = {
  breastfeeding: true,
  bottles: true,
  pumping: true,
  sleep: true,
  diapers: true,
  baths: true,
  medications: true,
  milk_stash: true,
  milestones: true,
}

/** What the household tracks. */
export function useFeatures(): Features {
  return useSettings().data?.features ?? ALL_ON
}

/** The household volume unit, `ml` until settings load. */
export function useVolumeUnit() {
  return useSettings().data?.units.volume ?? 'ml'
}

/** The household temperature unit, `c` until settings load. */
export function useTempUnit() {
  return useSettings().data?.units.temperature ?? 'c'
}

/** A child's medicines, archived ones too (old doses still need their names). */
export function useMedications(childId: string | undefined) {
  const q = (archived: boolean) => ({
    queryKey: ['medications', childId, archived],
    enabled: !!childId,
    queryFn: () => call(api.GET('/api/v1/medications', { params: { query: { child_id: childId!, archived } } })),
    staleTime: 60_000,
  })
  const current = useQuery(q(false))
  const archived = useQuery(q(true))
  return { current, archived }
}

/** Test types, current and archived (old results still need their names). */
export function useTestTypes() {
  const q = (archived: boolean) => ({
    queryKey: ['test-types', archived],
    queryFn: () => call(api.GET('/api/v1/test-types', { params: { query: { archived } } })),
    staleTime: 60_000,
  })
  return { current: useQuery(q(false)), archived: useQuery(q(true)) }
}

/** What `describeEntry` needs: units, medicine names and test types. */
export function useFmt(childId: string | undefined): Fmt {
  const s = useSettings().data
  const { current, archived } = useMedications(childId)
  const tt = useTestTypes()
  return useMemo(
    () => ({
      unit: s?.units.volume ?? 'ml',
      temp: s?.units.temperature ?? 'c',
      weight: s?.units.weight ?? 'kg',
      length: s?.units.length ?? 'cm',
      meds: new Map([...(archived.data ?? []), ...(current.data ?? [])].map((m) => [m.id, m])),
      tests: new Map([...(tt.archived.data ?? []), ...(tt.current.data ?? [])].map((t) => [t.id, t])),
    }),
    [s, current.data, archived.data, tt.current.data, tt.archived.data],
  )
}

const FIELDS = ['time_zone', 'night_start', 'night_end', 'units', 'side_suggestion', 'timer_limits_minutes', 'features'] as const

/** The fields of `f` that differ from `base`. */
export function changedSettings(f: Settings, base: Settings): Partial<Settings> {
  const out: Partial<Settings> = {}
  for (const k of FIELDS) if (JSON.stringify(f[k]) !== JSON.stringify(base[k])) Object.assign(out, { [k]: f[k] })
  return out
}
