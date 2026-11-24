import { useEffect, useState } from 'react'
import { api } from './api'

type Version = { version: string; commit: string }

export default function App() {
  const [version, setVersion] = useState<Version | null>(null)
  const [error, setError] = useState(false)

  useEffect(() => {
    api.GET('/api/v1/version').then(
      ({ data }) => (data ? setVersion(data) : setError(true)),
      () => setError(true),
    )
  }, [])

  return (
    <main className="shell">
      <img src="/icon.svg" alt="" width={96} height={96} />
      <h1>Baby Tracker</h1>
      <p className="muted">Sign-in comes in the next release.</p>
      <p className="version" aria-live="polite">
        {version ? `v${version.version} · ${version.commit.slice(0, 7)}` : error ? 'Server unreachable' : '…'}
      </p>
    </main>
  )
}
