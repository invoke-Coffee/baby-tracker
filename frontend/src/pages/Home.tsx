import { useState } from 'react'
import { Link } from 'react-router'
import type { User } from '../api'
import { useChild } from '../child'
import { DiaperSheet } from '../components/DiaperSheet'
import { StatusStrip } from '../components/StatusStrip'
import { useLogDiaper } from '../log'

export default function Home({ me }: { me: User }) {
  const { child, isPending } = useChild()
  const logDiaper = useLogDiaper(child?.id)
  const [sheet, setSheet] = useState<'diaper' | null>(null)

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

  return (
    <main className="home">
      <header className="home-head">
        <h1>{child.name}</h1>
      </header>
      <StatusStrip childId={child.id} />
      <div className="quick">
        <button className="quick-btn" onClick={() => setSheet('diaper')}>
          <span aria-hidden>🧷</span>Diaper
        </button>
      </div>
      <DiaperSheet open={sheet === 'diaper'} onClose={() => setSheet(null)} onSave={logDiaper} />
    </main>
  )
}
