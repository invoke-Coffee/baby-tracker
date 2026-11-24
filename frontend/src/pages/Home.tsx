import { Link } from 'react-router'
import type { User } from '../api'
import { Version } from '../Version'

export default function Home({ me }: { me: User }) {
  return (
    <main className="shell">
      <img src="/icon.svg" alt="" width={72} height={72} />
      <h1>Hi, {me.display_name}</h1>
      <p className="muted">Feeds, sleep and diapers arrive in the next releases.</p>
      <nav className="row">
        <Link to="/settings" className="button">
          Settings
        </Link>
      </nav>
      <Version />
    </main>
  )
}
