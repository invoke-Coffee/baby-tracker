import { useQueryClient, type QueryClient } from '@tanstack/react-query'
import { createStore } from 'idb-keyval'
import { useEffect, useState, useSyncExternalStore } from 'react'
import { meKey } from './me'
import { Outbox, type Queued } from './outbox'

let client: QueryClient | null = null
let dropped: (q: Queued, status: number, code?: string) => void = () => {}

/** Everything a care-record change can affect. */
export function invalidateRecords(qc: QueryClient) {
  for (const key of ['status', 'timeline', 'trash', 'percentiles', 'visit', 'visits', 'test-results', 'documents', 'stash', 'summary', 'milestones']) qc.invalidateQueries({ queryKey: [key] })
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
    let es: EventSource | null = null
    let downTimer: ReturnType<typeof setTimeout> | undefined
    let retryTimer: ReturnType<typeof setTimeout> | undefined
    let retries = 0
    let stopped = false
    const connect = () => {
      es = new EventSource('/api/v1/events')
      es.onmessage = (e) => {
        clearTimeout(downTimer)
        retries = 0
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
        if (ev.type.startsWith('medication.')) qc.invalidateQueries({ queryKey: ['medications'] })
        if (ev.type.startsWith('test_type.')) qc.invalidateQueries({ queryKey: ['test-types'] })
      }
      es.onerror = () => {
        // EventSource retries network errors by itself; only report it after a short grace.
        clearTimeout(downTimer)
        downTimer = setTimeout(() => setConnected(false), 4000)
        if (es?.readyState !== EventSource.CLOSED || stopped) return
        // A non-200 answer (401 after sign-out elsewhere, 502 during a deploy)
        // closes it for good. Recheck the session (signed out goes to the sign-in
        // page) and reconnect with backoff.
        qc.invalidateQueries({ queryKey: meKey })
        clearTimeout(retryTimer)
        retryTimer = setTimeout(connect, Math.min(30_000, 1000 * 2 ** retries++))
      }
    }
    connect()
    const onVisible = () => {
      if (document.visibilityState === 'visible') {
        qc.invalidateQueries()
        void outbox.flush()
      }
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => {
      stopped = true
      clearTimeout(downTimer)
      clearTimeout(retryTimer)
      es?.close()
      document.removeEventListener('visibilitychange', onVisible)
    }
  }, [qc])
  return connected
}
