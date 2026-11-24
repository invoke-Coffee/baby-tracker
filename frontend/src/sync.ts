import { useQueryClient, type QueryClient } from '@tanstack/react-query'
import { createStore } from 'idb-keyval'
import { useEffect, useState, useSyncExternalStore } from 'react'
import { Outbox, type Queued } from './outbox'

let client: QueryClient | null = null
let dropped: (q: Queued, status: number, code?: string) => void = () => {}

/** Everything a care-record change can affect. */
export function invalidateRecords(qc: QueryClient) {
  for (const key of ['status', 'timeline', 'trash']) qc.invalidateQueries({ queryKey: [key] })
}

export const outbox = new Outbox(
  createStore('baby-tracker', 'outbox'),
  (input, init) => fetch(input, init),
  () => client && invalidateRecords(client),
  (q, s, c) => dropped(q, s, c),
)

export function useOutbox() {
  return useSyncExternalStore(outbox.subscribe, outbox.getState)
}

/** Called once, high in the tree: wires the outbox to the query cache. */
export function useOutboxWiring(onDropped: (q: Queued, status: number, code?: string) => void) {
  const qc = useQueryClient()
  useEffect(() => {
    client = qc
    dropped = onDropped
    const flush = () => void outbox.flush()
    window.addEventListener('online', flush)
    const timer = setInterval(() => outbox.getState().pending.length && flush(), 20_000)
    flush()
    return () => {
      window.removeEventListener('online', flush)
      clearInterval(timer)
    }
  }, [qc, onDropped])
}

/**
 * One EventSource for the session. Each change invalidates what it touches;
 * a (re)connect or coming back to the foreground refetches everything shown,
 * because events sent while the stream was closed are lost.
 */
export function useLiveUpdates(): boolean {
  const qc = useQueryClient()
  const [connected, setConnected] = useState(true)
  useEffect(() => {
    const es = new EventSource('/api/v1/events')
    let downTimer: ReturnType<typeof setTimeout> | undefined
    es.onmessage = (e) => {
      clearTimeout(downTimer)
      setConnected(true)
      const ev = JSON.parse(e.data) as { type: string }
      if (ev.type === 'hello' || ev.type === 'resync') {
        qc.invalidateQueries()
        void outbox.flush()
        return
      }
      invalidateRecords(qc)
      if (ev.type.startsWith('child.')) qc.invalidateQueries({ queryKey: ['children'] })
      if (ev.type.startsWith('settings.')) qc.invalidateQueries({ queryKey: ['settings'] })
    }
    // EventSource retries by itself; only report it after a short grace.
    es.onerror = () => {
      clearTimeout(downTimer)
      downTimer = setTimeout(() => setConnected(false), 4000)
    }
    const onVisible = () => {
      if (document.visibilityState === 'visible') {
        qc.invalidateQueries()
        void outbox.flush()
      }
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => {
      clearTimeout(downTimer)
      es.close()
      document.removeEventListener('visibilitychange', onVisible)
    }
  }, [qc])
  return connected
}
