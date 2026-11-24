import 'fake-indexeddb/auto'
import { createStore } from 'idb-keyval'
import { describe, expect, it, vi } from 'vitest'
import { Outbox, type Queued } from './outbox'

let n = 0
const store = () => createStore(`test-${++n}`, 'outbox')
const item = (id: string): Queued => ({ id, path: '/api/v1/diapers', body: { id, kind: 'wet' }, queuedAt: '' })
const ok = () => Promise.resolve(new Response('{}', { status: 201 }))

describe('Outbox', () => {
  it('keeps entries while offline and sends them in order when back', async () => {
    let online = false
    const sent: string[] = []
    const fetcher = vi.fn((_: string, init: RequestInit) => {
      if (!online) return Promise.reject(new TypeError('offline'))
      sent.push(JSON.parse(init.body as string).id)
      return ok()
    })
    const box = new Outbox(store(), fetcher)
    await box.add(item('a'))
    await box.add(item('b'))
    await box.add(item('c'))
    await box.flush()
    expect(box.getState()).toMatchObject({ offline: true })
    expect(box.getState().pending.map((q) => q.id)).toEqual(['a', 'b', 'c'])

    online = true
    await box.flush()
    expect(sent).toEqual(['a', 'b', 'c'])
    expect(box.getState()).toEqual({ pending: [], offline: false })
  })

  it('survives a reload: the queue is in IndexedDB', async () => {
    const s = store()
    const down = () => Promise.reject(new TypeError('offline'))
    const first = new Outbox(s, down)
    await first.add(item('x'))
    await first.flush()
    const sent: string[] = []
    const second = new Outbox(s, (_, init) => {
      sent.push(JSON.parse(init.body as string).id)
      return ok()
    })
    await second.flush()
    expect(sent).toEqual(['x'])
  })

  it('drops what the server refuses, and keeps going', async () => {
    const dropped: number[] = []
    const fetcher = vi.fn((_: string, init: RequestInit) => {
      const id = JSON.parse(init.body as string).id
      return Promise.resolve(new Response('{}', { status: id === 'bad' ? 422 : 201 }))
    })
    const box = new Outbox(store(), fetcher, undefined, (_, status) => dropped.push(status))
    await box.add(item('bad'))
    await box.add(item('good'))
    await box.flush()
    expect(dropped).toEqual([422])
    expect(box.getState().pending).toEqual([])
  })

  it('keeps entries on server errors and when signed out', async () => {
    for (const status of [503, 401]) {
      const box = new Outbox(store(), () => Promise.resolve(new Response('{}', { status })))
      await box.add(item('k'))
      await box.flush()
      expect(box.getState().pending).toHaveLength(1)
    }
  })

  it('can take an entry back before it is sent (undo)', async () => {
    const box = new Outbox(store(), () => Promise.reject(new TypeError('offline')))
    await box.add(item('u'))
    expect(await box.remove('u')).toBe(true)
    expect(await box.remove('u')).toBe(false)
    expect(box.getState().pending).toEqual([])
  })

  it('changes a queued body, but not one already on its way', async () => {
    let release: (r: Response) => void = () => {}
    const bodies: unknown[] = []
    const box = new Outbox(store(), (_, init) => {
      bodies.push(JSON.parse(init.body as string))
      return new Promise((r) => (release = r))
    })
    await box.add({ ...item('x'), body: { started_at: 'a' } })
    // add() starts a flush: 'x' is in flight now.
    await vi.waitFor(() => expect(bodies).toHaveLength(1))
    expect(await box.update('x', { started_at: 'b' })).toBe(false)
    expect(await box.remove('x')).toBe(false)
    release(new Response('{}', { status: 201 }))
    await box.flush()
    expect(box.getState().pending).toEqual([])

    const offline = new Outbox(store(), () => Promise.reject(new TypeError('offline')))
    await offline.add({ ...item('y'), body: { started_at: 'a' } })
    await offline.flush()
    expect(await offline.update('y', { started_at: 'b' })).toBe(true)
    expect(offline.getState().pending[0].body).toEqual({ started_at: 'b' })
  })
})
