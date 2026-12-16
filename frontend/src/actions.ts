import { useQueryClient } from '@tanstack/react-query'
import { useMemo } from 'react'
import { send } from './api'
import type { DiaperFields } from './components/DiaperSheet'
import { describeDiaper, type Kind } from './diapers'
import { doseAmount, PATHS, type Medication, type RecordType, type Side, type TempMethod } from './records'
import { invalidateRecords, outbox } from './sync'
import { earlierSteps } from './timers'
import { useToast, type ToastAction } from './toast-context'
import { temperature, volume, type TempUnit, type VolumeUnit } from './units'

type Body = Record<string, unknown>
const now = () => new Date().toISOString()
const minsAgo = (iso: string, m: number) => new Date(Date.parse(iso) - m * 60_000).toISOString()
type Timed = 'sleep' | 'feed' | 'pump'

/**
 * Every quick-log action. Creates, timer starts and timer stops go through
 * the outbox (they work offline and are safe to resend); switch, pause and
 * resume need the server.
 */
export function useActions(childId: string | undefined, unit: VolumeUnit = 'ml', temp: TempUnit = 'c') {
  const toast = useToast()
  const qc = useQueryClient()
  return useMemo(() => {
    const queue = (id: string, path: string, body: Body) => outbox.add({ id, path, body, queuedAt: now() })
    const refresh = () => invalidateRecords(qc)

    /** Undo a create or start: drop it from the queue, or delete it. */
    const undo = (type: RecordType, id: string) => async () => {
      if (await outbox.remove(id)) return
      await outbox.flush()
      await send('DELETE', `${PATHS[type]}/${id}`).catch(() => {})
      refresh()
    }

    /** Move a start or end earlier: in the queue if it's still there, else by PATCH. */
    const shift = (type: Timed, queueId: string, recordId: string, field: 'started_at' | 'ended_at', at: string) => async () => {
      if (await outbox.update(queueId, { [field]: at })) return
      await outbox.flush()
      try {
        const rec = await send<{ updated_at: string }>('GET', `${PATHS[type]}/${recordId}`)
        await send('PATCH', `${PATHS[type]}/${recordId}`, { updated_at: rec.updated_at, [field]: at })
      } catch {
        toast({ message: 'Couldn’t change the time. Edit it from the timeline.' })
      }
      refresh()
    }

    /** "N min earlier" toasts; for a stop, only those still after `notBefore` (the start). */
    const earlier = (type: Timed, queueId: string, recordId: string, field: 'started_at' | 'ended_at', from: string, notBefore?: string): ToastAction[] =>
      earlierSteps(from, notBefore).map((m) => ({ label: `${m} min earlier`, run: shift(type, queueId, recordId, field, minsAgo(from, m)) }))

    const start = async (type: Timed, body: Body, label: string) => {
      const id = crypto.randomUUID()
      const started_at = (body.started_at as string) ?? now()
      await queue(id, `${PATHS[type]}/start`, { id, ...body, started_at })
      toast({
        message: label,
        actions: [{ label: 'Undo', run: undo(type, id) }, ...(body.started_at ? [] : earlier(type, id, id, 'started_at', started_at))],
      })
      return id
    }

    const stop = async (type: Timed, id: string, label: string, body: Body = {}, startedAt?: string) => {
      const ended_at = (body.ended_at as string) ?? now()
      const qid = `stop:${id}`
      await queue(qid, `${PATHS[type]}/${id}/stop`, { ...body, ended_at })
      toast({ message: label, actions: body.ended_at ? [] : earlier(type, qid, id, 'ended_at', ended_at, startedAt) })
    }

    const online = async (path: string, body: Body = {}) => {
      try {
        await send('POST', path, body)
      } catch {
        toast({ message: 'That needs a connection. Try again in a moment.' })
      }
      refresh()
    }

    const create = async (type: RecordType, body: Body, message: string) => {
      const id = crypto.randomUUID()
      await queue(id, PATHS[type], { id, ...body })
      toast({ message, actions: [{ label: 'Undo', run: undo(type, id) }] })
    }

    return {
      diaper: async (f: Partial<DiaperFields> & { kind: Kind }) => {
        if (!childId) return
        const d = { kind: f.kind, color: f.color ?? null, consistency: f.consistency ?? null }
        await create('diaper', { child_id: childId, ...d, at: f.at ?? now(), note: f.note?.trim() || null }, `${describeDiaper(d)} logged`)
      },
      startSleep: (started_at?: string) => childId && start('sleep', { child_id: childId, started_at }, 'Sleep started'),
      stopSleep: (id: string, ended_at?: string, started_at?: string) => stop('sleep', id, 'Awake: sleep ended', { ended_at }, started_at),
      startFeed: (side: Side, started_at?: string) =>
        childId && start('feed', { child_id: childId, side, started_at }, `Feeding on the ${side} side`),
      stopFeed: (id: string, ended_at?: string, started_at?: string) => stop('feed', id, 'Feed ended', { ended_at }, started_at),
      switchFeed: (id: string) => online(`/api/v1/feeds/${id}/switch`),
      pauseFeed: (id: string) => online(`/api/v1/feeds/${id}/pause`),
      resumeFeed: (id: string, side: Side) => online(`/api/v1/feeds/${id}/resume`, { side }),
      bottle: (b: { breast_milk_ml: number; formula_ml: number; leftover_ml: number | null; started_at: string; note: string }) =>
        childId &&
        create(
          'feed',
          { child_id: childId, kind: 'bottle', ...b, note: b.note.trim() || null },
          `Bottle of ${volume(b.breast_milk_ml + b.formula_ml, unit)} logged`,
        ),
      pastFeed: (f: { started_at: string; ended_at: string; side: Side | null; note: string }) =>
        childId && create('feed', { child_id: childId, kind: 'breast', ...f, side: f.side ?? undefined, note: f.note.trim() || null }, 'Feed logged'),
      pastSleep: (s: { started_at: string; ended_at: string; note: string }) =>
        childId && create('sleep', { child_id: childId, ...s, note: s.note.trim() || null }, 'Sleep logged'),
      startPump: (started_at?: string) => start('pump', { started_at }, 'Pumping started'),
      stopPump: (id: string, amounts: Body, ended_at?: string, started_at?: string) =>
        stop('pump', id, 'Pump ended', { ...amounts, ended_at }, started_at),
      pastPump: (p: Body & { note: string }) => create('pump', { ...p, note: p.note.trim() || null }, 'Pump logged'),
      /** Log a dose; the server checks the limits again and keeps it either way. */
      dose: (m: Medication, d: { given_at?: string; dose?: number; note?: string } = {}) =>
        create(
          'dose',
          { medication_id: m.id, given_at: d.given_at ?? now(), dose: d.dose ?? m.dose, note: d.note?.trim() || null },
          `${m.name}: ${doseAmount(d.dose ?? m.dose, m.dose_unit)} logged`,
        ),
      /** Several measurements at once (a visit usually gives all three). */
      measurements: async (ms: { type: string; value: number }[], at: { measured_at: string; source: 'doctor' | 'home'; note: string; appointment_id?: string }) => {
        if (!childId) return
        for (const m of ms) {
          const id = crypto.randomUUID()
          await queue(id, PATHS.measurement, { id, child_id: childId, ...m, ...at, note: at.note.trim() || null })
        }
        toast({ message: ms.length === 1 ? 'Measurement logged' : `${ms.length} measurements logged` })
      },
      bath: (b: { bathed_at?: string; note?: string }) =>
        childId && create('bath', { child_id: childId, bathed_at: b.bathed_at ?? now(), note: b.note?.trim() || null }, 'Bath logged'),
      temperature: (t: { temp_cc: number; method: TempMethod; taken_at: string; note: string }) =>
        childId &&
        create('temperature', { child_id: childId, ...t, note: t.note.trim() || null }, `Temperature ${temperature(t.temp_cc, temp)} logged`),
    }
  }, [childId, unit, temp, toast, qc])
}

export type Actions = ReturnType<typeof useActions>
