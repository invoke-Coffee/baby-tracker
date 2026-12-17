import { useQuery } from '@tanstack/react-query'
import { useSyncExternalStore } from 'react'
import { api, call } from './api'
import type { components } from './api-types'

export type Child = components['schemas']['Child']

export function useChildren() {
  return useQuery({ queryKey: ['children'], queryFn: () => call(api.GET('/api/v1/children')) })
}

/** The chosen child, or the oldest when none (or one no longer listed) was chosen. */
export function pickChild<T extends { id: string }>(list: T[], chosen: string | null): T | undefined {
  return list.find((c) => c.id === chosen) ?? list[0]
}

// Which child this device is looking at. A per-device convenience, so it
// lives in localStorage; every page follows it.
const KEY = 'bt.child'
const listeners = new Set<() => void>()
let chosen: string | null = (() => {
  try {
    return localStorage.getItem(KEY)
  } catch {
    return null
  }
})()

export function chooseChild(id: string) {
  chosen = id
  try {
    localStorage.setItem(KEY, id)
  } catch {
    // Private mode: the choice lasts until reload.
  }
  listeners.forEach((l) => l())
}

function subscribe(l: () => void) {
  listeners.add(l)
  return () => {
    listeners.delete(l)
  }
}

export function useChild() {
  const children = useChildren()
  const id = useSyncExternalStore(subscribe, () => chosen)
  return { ...children, child: pickChild(children.data ?? [], id) }
}
