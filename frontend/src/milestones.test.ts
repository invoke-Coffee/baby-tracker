import { expect, it } from 'vitest'
import { ageWords, checklistName, sectionOrder } from './milestones'

it('names checklists the way the CDC does', () => {
  expect([2, 9, 12, 15, 18, 24, 30, 36].map(checklistName)).toEqual(['2 months', '9 months', '1 year', '15 months', '18 months', '2 years', '2½ years', '3 years'])
})

it('says an age in words', () => {
  expect(ageWords(1)).toBe('1 day')
  expect(ageWords(20)).toBe('2 weeks')
  expect(ageWords(140)).toBe('4 months')
  expect(ageWords(800)).toBe('2 years 2 months')
  expect(ageWords(731)).toBe('2 years')
})

it('puts the checklist due now first, then the next one', () => {
  expect(sectionOrder([2, 4, 6, 9], 4, 6)).toEqual([4, 6, 2, 9])
  expect(sectionOrder([2, 4, 6], null, 2)).toEqual([2, 4, 6])
  expect(sectionOrder([2, 4, 6], 6, null)).toEqual([6, 2, 4])
})
