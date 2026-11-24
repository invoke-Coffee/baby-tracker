// The offline quick-log queue. A tap gets a client id and the tap time and is
// stored in IndexedDB before it's sent, so nothing is lost when the server
// can't be reached. Creates are idempotent by id, so resending is safe.
import { get, set, type UseStore } from 'idb-keyval'

/** A queued POST: a create, a timer start (both with a client id) or a stop. */
export type Queued = {
  /** The record's client id for creates and starts; `stop:<record id>` for stops. */
  id: string
  path: string
  body: Record<string, unknown>
  queuedAt: string
}

export type OutboxState = { pending: readonly Queued[]; offline: boolean }

type Fetch = (input: string, init: RequestInit) => Promise<Response>

export class Outbox {
  private state: OutboxState = { pending: [], offline: false }
  private listeners = new Set<() => void>()
  private flushing: Promise<void> | null = null
  /** The entry being sent right now: too late to change or take back. */
  private inFlight: string | null = null
  private loaded: Promise<void>
  private store: UseStore
  private fetcher: Fetch
  private onSent: (q: Queued) => void
  private onDropped: (q: Queued, status: number, code?: string) => void

  constructor(
    store: UseStore,
    fetcher: Fetch,
    onSent: (q: Queued) => void = () => {},
    onDropped: (q: Queued, status: number, code?: string) => void = () => {},
  ) {
    this.store = store
    this.fetcher = fetcher
    this.onSent = onSent
    this.onDropped = onDropped
    this.loaded = get<Queued[]>('pending', store).then((p) => {
      this.set({ pending: [...(p ?? []), ...this.state.pending] })
    })
  }

  getState = () => this.state
  subscribe = (fn: () => void) => {
    this.listeners.add(fn)
    return () => this.listeners.delete(fn)
  }

  private set(patch: Partial<OutboxState>) {
    this.state = { ...this.state, ...patch }
    this.listeners.forEach((fn) => fn())
  }

  private async persist() {
    await set('pending', this.state.pending, this.store)
  }

  async add(q: Queued) {
    await this.loaded
    this.set({ pending: [...this.state.pending, q] })
    await this.persist()
    void this.flush()
  }

  /** Change a queued entry's body before it's sent. False if it already went. */
  async update(id: string, patch: Record<string, unknown>): Promise<boolean> {
    await this.loaded
    if (id === this.inFlight || !this.state.pending.some((q) => q.id === id)) return false
    this.set({ pending: this.state.pending.map((q) => (q.id === id ? { ...q, body: { ...q.body, ...patch } } : q)) })
    await this.persist()
    return true
  }

  /** Take an entry out before it's sent. False if it already went. */
  async remove(id: string): Promise<boolean> {
    await this.loaded
    if (id === this.inFlight || !this.state.pending.some((q) => q.id === id)) return false
    this.set({ pending: this.state.pending.filter((q) => q.id !== id) })
    await this.persist()
    return true
  }

  /** Send everything in order. One flush at a time; resolves when done. */
  flush(): Promise<void> {
    this.flushing ??= this.run().finally(() => (this.flushing = null))
    return this.flushing
  }

  private async run() {
    await this.loaded
    while (this.state.pending.length > 0) {
      const q = this.state.pending[0]
      let res: Response
      this.inFlight = q.id
      try {
        res = await this.fetcher(q.path, {
          method: 'POST',
          credentials: 'same-origin',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify(q.body),
        })
      } catch {
        this.set({ offline: true })
        return // network down: keep everything, try again later
      } finally {
        this.inFlight = null
      }
      if (res.status >= 500 || res.status === 401 || res.status === 429) {
        // Server trouble, signed out, or throttled: keep it and stop for now.
        this.set({ offline: res.status >= 500 })
        return
      }
      this.set({ offline: false, pending: this.state.pending.filter((p) => p.id !== q.id) })
      await this.persist()
      if (res.ok) this.onSent(q)
      else this.onDropped(q, res.status, await errorCode(res)) // refused; retrying won't help
    }
    this.set({ offline: false })
  }
}

async function errorCode(res: Response): Promise<string | undefined> {
  try {
    return (await res.json())?.error?.code
  } catch {
    return undefined
  }
}
