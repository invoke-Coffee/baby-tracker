import { useQueryClient } from '@tanstack/react-query'
import { useCallback, type ReactNode } from 'react'
import { NavLink } from 'react-router'
import { useNightPalette } from '../night'
import type { Queued } from '../outbox'
import { invalidateRecords, useLiveUpdates, useOutbox, useOutboxWiring } from '../sync'
import { useToast } from '../toast-context'
import { ChildPicker } from './ChildPicker'

const TABS = [
  { to: '/', label: 'Home', icon: '⌂' },
  { to: '/timeline', label: 'Timeline', icon: '☰' },
  { to: '/trends', label: 'Trends', icon: '▥' },
  { to: '/health', label: 'Health', icon: '♡' },
  { to: '/settings', label: 'Settings', icon: '⚙' },
]

export function Layout({ children }: { children: ReactNode }) {
  const toast = useToast()
  const qc = useQueryClient()
  const onDropped = useCallback(
    (_: Queued, status: number, code?: string) => {
      if (code === 'timer_already_running') {
        // Someone else started one first: theirs is the timer now.
        toast({ message: 'That timer was already running on another phone. Showing that one.' })
        invalidateRecords(qc)
        return
      }
      toast({ message: `The server refused a queued entry (${status}). Please log it again.` })
    },
    [toast, qc],
  )
  useOutboxWiring(onDropped)
  useNightPalette()
  const live = useLiveUpdates()
  const box = useOutbox()
  const waiting = box.pending.length
  const offline = box.offline || !live
  return (
    <div className="app">
      {(offline || waiting > 0) && (
        <div className={offline ? 'banner warn' : 'banner'} role="status">
          {offline ? 'Can’t reach the server.' : 'Sending…'}
          {waiting > 0 && ` ${waiting} ${waiting === 1 ? 'entry' : 'entries'} waiting to send.`}
        </div>
      )}
      <div className="content">
        <ChildPicker />
        {children}
      </div>
      <nav className="tabs" aria-label="Main">
        {TABS.map((t) => (
          <NavLink key={t.to} to={t.to} end className={({ isActive }) => (isActive ? 'tab on' : 'tab')}>
            <span aria-hidden>{t.icon}</span>
            {t.label}
          </NavLink>
        ))}
      </nav>
    </div>
  )
}
