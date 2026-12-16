type Dose = { medication: string; dose: number; dose_unit: string; given_at: string }

/** Doses by medicine, then by amount ("1.25 ml"), each with its times in order given. */
export function dosesByAmount(doses: readonly Dose[]): [string, [string, string[]][]][] {
  const meds = new Map<string, Map<string, string[]>>()
  for (const d of doses) {
    const amounts = meds.get(d.medication) ?? new Map<string, string[]>()
    const amount = `${d.dose} ${d.dose_unit}`
    amounts.set(amount, [...(amounts.get(amount) ?? []), d.given_at])
    meds.set(d.medication, amounts)
  }
  return [...meds].map(([m, a]) => [m, [...a]])
}
