import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useState, type FormEvent } from 'react'
import { useLocation, useNavigate } from 'react-router'
import { api, call, describe } from '../api'
import { meKey } from '../me'
import { Version } from '../Version'

export default function Login() {
  const qc = useQueryClient()
  const navigate = useNavigate()
  const location = useLocation()
  const [username, setUsername] = useState('')
  const [password, setPassword] = useState('')

  const login = useMutation({
    mutationFn: () => call(api.POST('/api/v1/auth/login', { body: { username, password } })),
    onSuccess: (user) => {
      qc.setQueryData(meKey, user)
      const from = (location.state as { from?: string } | null)?.from
      navigate(from && from !== '/login' ? from : '/', { replace: true })
    },
  })

  function submit(e: FormEvent) {
    e.preventDefault()
    login.mutate()
  }

  // A real <form> with name/autocomplete attributes, so password managers
  // offer to fill and save it.
  return (
    <main className="shell narrow">
      <img src="/icon.svg" alt="" width={72} height={72} />
      <h1>Baby Tracker</h1>
      <form method="post" action="/api/v1/auth/login" onSubmit={submit} className="stack" aria-label="Sign in">
        <label>
          Username
          <input
            name="username"
            id="username"
            autoComplete="username"
            autoCapitalize="none"
            autoCorrect="off"
            spellCheck={false}
            required
            value={username}
            onChange={(e) => setUsername(e.target.value)}
          />
        </label>
        <label>
          Password
          <input
            name="password"
            id="password"
            type="password"
            autoComplete="current-password"
            required
            value={password}
            onChange={(e) => setPassword(e.target.value)}
          />
        </label>
        {login.isError && (
          <p role="alert" className="error">
            {describe(login.error)}
          </p>
        )}
        <button type="submit" className="primary" disabled={login.isPending}>
          {login.isPending ? 'Signing in…' : 'Sign in'}
        </button>
      </form>
      <Version />
    </main>
  )
}
