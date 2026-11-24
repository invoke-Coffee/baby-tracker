import { useQueryClient } from '@tanstack/react-query'
import { useCallback } from 'react'
import { api, call } from './api'
import { describeDiaper, type Kind } from './diapers'
import type { DiaperFields } from './components/DiaperSheet'
import { invalidateRecords, outbox } from './sync'
import { useToast } from './toast-context'

/** Queue a diaper (works offline) and offer Undo for 5 seconds. */
export function useLogDiaper(childId: string | undefined) {
  const toast = useToast()
  const qc = useQueryClient()
  return useCallback(
    async (f: Partial<DiaperFields> & { kind: Kind }) => {
      if (!childId) return
      const id = crypto.randomUUID()
      const body = {
        id,
        child_id: childId,
        kind: f.kind,
        at: f.at ?? new Date().toISOString(),
        color: f.color ?? null,
        consistency: f.consistency ?? null,
        note: f.note?.trim() || null,
      }
      await outbox.add({ id, path: '/api/v1/diapers', body, queuedAt: new Date().toISOString() })
      toast({
        message: `${describeDiaper({ kind: f.kind, color: f.color ?? null, consistency: f.consistency ?? null })} logged`,
        action: {
          label: 'Undo',
          run: async () => {
            if (await outbox.remove(id)) return
            await outbox.flush() // it may be in flight; let it land, then delete it
            await call(api.DELETE('/api/v1/diapers/{id}', { params: { path: { id } } })).catch(() => {})
            invalidateRecords(qc)
          },
        },
      })
    },
    [childId, toast, qc],
  )
}
