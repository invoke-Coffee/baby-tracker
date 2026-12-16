import { useEffect, useState } from 'react'
import type { useActions } from '../actions'
import { sideLabel, stopwatch } from '../records'
import type { Timer } from '../timers'
import { Sheet } from './Sheet'
import { TimePicks } from './TimePicks'

function useSecond() {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(t)
  }, [])
  return now
}

const LABEL = { sleep: 'Sleeping', feed: 'Feeding', pump: 'Pumping' } as const
const ICON = { sleep: '🌙', feed: '🍼', pump: '🥛' } as const

/**
 * One row per running timer, each with its own Stop. A timer past its limit
 * says "Still going?" and Stop then asks when it really ended.
 */
export function TimerBanner({
  timers,
  actions,
  names,
  onStopPump,
}: {
  timers: Timer[]
  actions: ReturnType<typeof useActions>
  names: Map<string, string>
  onStopPump: (t: Timer, endedAt?: string) => void
}) {
  const now = useSecond()
  const [ending, setEnding] = useState<Timer | null>(null)
  const [endAt, setEndAt] = useState<string | undefined>(undefined)
  if (timers.length === 0) return null
  const stop = (t: Timer, at?: string) => {
    if (t.type === 'sleep') void actions.stopSleep(t.id, at, t.started_at)
    else if (t.type === 'feed') void actions.stopFeed(t.id, at, t.started_at)
    else onStopPump(t, at)
  }
  return (
    <section className="timers" aria-label="Running timers">
      {timers.map((t) => {
        const who = t.started_by ? names.get(t.started_by) : undefined
        const what =
          t.type === 'feed'
            ? t.side
              ? `${LABEL.feed} · ${sideLabel(t.side)}`
              : `${LABEL.feed} · paused`
            : t.type === 'sleep'
              ? `${LABEL.sleep}${t.sleep_kind === 'night' ? ' · night' : ''}`
              : `${LABEL.pump}${who ? ` · ${who}` : ''}`
        return (
          <div key={t.id} className={t.overdue ? 'timer overdue' : 'timer'}>
            <span className="timer-icon" aria-hidden>
              {ICON[t.type]}
            </span>
            <div className="timer-text">
              <strong>{what}</strong>
              <span className="small muted">
                {t.overdue ? 'Still going? ' : ''}
                {t.pending ? 'waiting to send' : who && t.type !== 'pump' ? `started by ${who}` : ''}
              </span>
            </div>
            <span className="timer-clock" aria-label="elapsed">
              {stopwatch(t.started_at, now)}
            </span>
            <div className="timer-actions">
              {t.type === 'feed' && !t.pending && (
                <>
                  {t.side ? (
                    <>
                      <button onClick={() => actions.switchFeed(t.id)}>Switch</button>
                      <button onClick={() => actions.pauseFeed(t.id)}>Pause</button>
                    </>
                  ) : (
                    <>
                      <button onClick={() => actions.resumeFeed(t.id, 'left')}>Left</button>
                      <button onClick={() => actions.resumeFeed(t.id, 'right')}>Right</button>
                    </>
                  )}
                </>
              )}
              <button
                className="primary"
                onClick={() => {
                  if (t.overdue) {
                    setEndAt(undefined)
                    setEnding(t)
                  } else if (t.type === 'pump') onStopPump(t)
                  else stop(t)
                }}
              >
                Stop
              </button>
            </div>
          </div>
        )
      })}
      <Sheet open={!!ending} onClose={() => setEnding(null)} title="When did it end?">
        {ending && (
          <div className="stack">
            <p className="muted">
              Started {new Date(ending.started_at).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })}. If it ended a
              while ago, pick when.
            </p>
            <TimePicks label="Ended" minutes={[10, 20, 30]} value={endAt} onChange={setEndAt} />
            {endAt && endAt < ending.started_at && (
              <p className="error" role="alert">
                That’s before it started.
              </p>
            )}
            <button
              className="primary"
              disabled={!!endAt && endAt < ending.started_at}
              onClick={() => {
                stop(ending, endAt)
                setEnding(null)
              }}
            >
              Stop
            </button>
          </div>
        )}
      </Sheet>
    </section>
  )
}
