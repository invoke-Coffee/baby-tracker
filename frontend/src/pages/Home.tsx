import { useState } from 'react'
import { Link } from 'react-router'
import { useActions } from '../actions'
import type { User } from '../api'
import { useChild } from '../child'
import { BathSheet } from '../components/BathSheet'
import { DiaperSheet } from '../components/DiaperSheet'
import { FeedSheet } from '../components/FeedSheet'
import { MedsSheet } from '../components/MedsSheet'
import { PumpSheet, type Stopping } from '../components/PumpSheet'
import { StatusStrip } from '../components/StatusStrip'
import { TimerBanner } from '../components/TimerBanner'
import { useFeatures, useTempUnit, useVolumeUnit } from '../settings'
import { useTimers } from '../timers'
import { useNames } from '../users'
import { useOutbox } from '../sync'
import { lastUsed } from '../bottle'

type SheetName = 'diaper' | 'feed' | 'pump' | 'bath' | 'meds' | null

export default function Home({ me }: { me: User }) {
  const { child, isPending } = useChild()
  const unit = useVolumeUnit()
  const temp = useTempUnit()
  const on = useFeatures()
  const medsOn = on.medications
  const feedsOn = on.breastfeeding || on.bottles
  const actions = useActions(child?.id, unit, temp)
  const names = useNames()
  const { status, timers } = useTimers(child?.id, me.id)
  const [sheet, setSheet] = useState<SheetName>(null)
  const [stoppingPump, setStoppingPump] = useState<Stopping | null>(null)
  const pending = useOutbox().pending

  if (isPending) return <p className="center muted">Loading…</p>
  if (!child)
    return (
      <main className="shell">
        <h1>Welcome, {me.display_name}</h1>
        {me.is_admin ? (
          <p>
            Start by <Link to="/settings#children">adding your baby</Link>.
          </p>
        ) : (
          <p className="muted">An admin needs to add the baby first.</p>
        )}
      </main>
    )

  const sleeping = timers.find((t) => t.type === 'sleep')
  const last = lastUsed(child.id, status.data, pending)
  const myPump = timers.find((t) => t.type === 'pump' && t.started_by === me.id)
  // In two columns, the Meds button fills its own row only after an even number of buttons.
  const buttons = [feedsOn, on.sleep || sleeping, on.diapers, on.pumping || myPump, on.baths].filter(Boolean).length
  const openPumpStop = (s: Stopping) => {
    setStoppingPump(s)
    setSheet('pump')
  }

  return (
    <main className="home">
      <header className="home-head">
        <h1>{child.name}</h1>
      </header>
      <StatusStrip childId={child.id} status={status.data} timers={timers} unit={unit} temp={temp} names={names} myId={me.id} />
      <TimerBanner timers={timers} actions={actions} names={names} onStopPump={(t, ended_at) => openPumpStop({ id: t.id, started_at: t.started_at, ended_at })} />
      <div className="quick">
        {feedsOn && (
          <button className="quick-btn" onClick={() => setSheet('feed')}>
            <span aria-hidden>🍼</span>Feed
          </button>
        )}
        {/* A sleep or pump still running when its feature went off can still be stopped. */}
        {(on.sleep || sleeping) && (
          <button
            className={sleeping ? 'quick-btn on' : 'quick-btn'}
            onClick={() => (sleeping ? actions.stopSleep(sleeping.id, undefined, sleeping.started_at) : actions.startSleep())}
          >
            <span aria-hidden>{sleeping ? '☀️' : '🌙'}</span>
            {sleeping ? 'Woke up' : 'Sleep'}
          </button>
        )}
        {on.diapers && (
          <button className="quick-btn" onClick={() => setSheet('diaper')}>
            <span aria-hidden>🧷</span>Diaper
          </button>
        )}
        {(on.pumping || myPump) && (
          <button className="quick-btn" onClick={() => (myPump ? openPumpStop({ id: myPump.id, started_at: myPump.started_at }) : setSheet('pump'))}>
            <span aria-hidden>🥛</span>
            {myPump ? 'Stop pump' : 'Pump'}
          </button>
        )}
        {on.baths && (
          <button className="quick-btn" onClick={() => setSheet('bath')}>
            <span aria-hidden>🛁</span>Bath
          </button>
        )}
        <button className={buttons % 2 ? 'quick-btn' : 'quick-btn wide'} onClick={() => setSheet('meds')}>
          <span aria-hidden>{medsOn ? '💊' : '🌡️'}</span>
          {medsOn ? 'Meds & temperature' : 'Temperature'}
        </button>
      </div>
      <MedsSheet
        open={sheet === 'meds'}
        onClose={() => setSheet(null)}
        meds={status.data?.medications ?? []}
        showMeds={medsOn}
        actions={actions}
        temp={temp}
        lastTemperature={status.data?.last_temperature}
        startOn="meds"
      />
      <DiaperSheet open={sheet === 'diaper'} onClose={() => setSheet(null)} onSave={actions.diaper} />
      <BathSheet open={sheet === 'bath'} onClose={() => setSheet(null)} onSave={actions.bath} />
      <FeedSheet
        open={sheet === 'feed'}
        onClose={() => setSheet(null)}
        actions={actions}
        running={timers.find((t) => t.type === 'feed') ?? null}
        names={names}
        suggested={status.data?.suggested_side}
        presets={status.data?.bottle_presets_ml ?? []}
        last={last.bottle}
        initial={last.kind ?? 'breast'}
        unit={unit}
        breast={on.breastfeeding}
        bottle={on.bottles}
      />
      <PumpSheet
        open={sheet === 'pump'}
        onClose={() => {
          setSheet(null)
          setStoppingPump(null)
        }}
        actions={actions}
        unit={unit}
        stopping={stoppingPump}
        stashMl={status.data?.milk_stash_ml == null ? undefined : Number(status.data.milk_stash_ml)}
      />
    </main>
  )
}
