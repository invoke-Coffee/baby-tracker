import { useMutation, useQueryClient } from '@tanstack/react-query'
import { send } from './api'
import type { AppointmentFields, ResultFields } from './components/VisitForms'
import type { Appointment, TestResult } from './records'
import { invalidateRecords } from './sync'
import { useToast } from './toast-context'

/** Visits and test results are entered after the fact, online (not quick-logs). */
export function useResultActions(childId: string | undefined) {
  const qc = useQueryClient()
  const toast = useToast()
  const create = useMutation({
    mutationFn: (f: ResultFields) => send<TestResult>('POST', `/api/v1/children/${childId}/test-results`, { id: crypto.randomUUID(), ...f }),
    onSuccess: () => {
      invalidateRecords(qc)
      toast({ message: 'Test result saved' })
    },
  })
  const visit = useMutation({
    mutationFn: (f: AppointmentFields) =>
      send<Appointment>('POST', '/api/v1/appointments', {
        id: crypto.randomUUID(),
        child_id: childId,
        visited_at: f.visited_at,
        provider: f.provider || null,
        reason: f.reason || null,
        notes: f.notes || null,
      }),
    onSuccess: () => invalidateRecords(qc),
  })
  return { create, visit }
}
