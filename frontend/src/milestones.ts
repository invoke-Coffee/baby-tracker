// Pure helpers for the milestones page (kept apart so vitest needn't load the outbox).

export type Category = 'social' | 'language' | 'cognitive' | 'movement'

export const CATEGORY: Record<Category, string> = {
  social: 'Social and emotional',
  language: 'Language and communication',
  cognitive: 'Learning and problem-solving',
  movement: 'Movement and physical',
}

/** "4 months", "1 year", "2½ years": how the CDC names its checklists. */
export function checklistName(months: number): string {
  if (months < 12) return `${months} months`
  if (months === 12) return '1 year'
  if (months === 15 || months === 18) return `${months} months`
  const years = months / 12
  return Number.isInteger(years) ? `${years} years` : `${Math.floor(years)}½ years`
}

/** An age in days, in words: weeks under three months, then months, then years and months. */
export function ageWords(days: number): string {
  if (days < 14) return `${days} ${days === 1 ? 'day' : 'days'}`
  if (days < 91) return `${Math.floor(days / 7)} weeks`
  const months = Math.floor(days / 30.4375)
  if (months < 24) return `${months} months`
  const y = Math.floor(months / 12)
  const m = months % 12
  return m ? `${y} years ${m} ${m === 1 ? 'month' : 'months'}` : `${y} years`
}

/** Checklist ages in order: the one due now first, then the next, then the rest from youngest. */
export function sectionOrder(ages: number[], current: number | null | undefined, next: number | null | undefined): number[] {
  const first = [current, next].filter((a): a is number => a != null && ages.includes(a))
  return [...first, ...ages.filter((a) => !first.includes(a))]
}
