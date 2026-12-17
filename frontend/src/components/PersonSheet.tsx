import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { api, call, describe, type User } from '../api'
import { deviceName } from '../device'
import { Sheet } from './Sheet'

/**
 * An admin's view of someone else: name, email, admin, a new password,
 * where they're signed in, and disabling the account (it can't be deleted:
 * their records keep naming them).
 */
export function PersonSheet({ user, onClose }: { user: User | null; onClose: () => void }) {
  return (
    <Sheet open={!!user} onClose={onClose} title={user?.display_name ?? ''}>
      {user && <Person key={user.id} user={user} onClose={onClose} />}
    </Sheet>
  )
}

function Person({ user, onClose }: { user: User; onClose: () => void }) {
  const qc = useQueryClient()
  const [name, setName] = useState(user.display_name)
  const [email, setEmail] = useState(user.email ?? '')
  const [admin, setAdmin] = useState(user.is_admin)
  const [password, setPassword] = useState('')
  const patch = (body: Record<string, unknown>) => call(api.PATCH('/api/v1/users/{id}', { params: { path: { id: user.id } }, body }))
  const done = () => {
    qc.invalidateQueries({ queryKey: ['users'] })
    onClose()
  }
  const save = useMutation({
    mutationFn: () => {
      const body: Record<string, unknown> = {}
      if (name.trim() !== user.display_name) body.display_name = name.trim()
      if (email.trim() !== (user.email ?? '')) body.email = email.trim() || null
      if (admin !== user.is_admin) body.is_admin = admin
      if (password) body.password = password
      return patch(body)
    },
    onSuccess: done,
  })
  const toggle = useMutation({ mutationFn: (disabled: boolean) => patch({ disabled }), onSuccess: done })

  const sessionsKey = ['sessions', user.id]
  const sessions = useQuery({ queryKey: sessionsKey, queryFn: () => call(api.GET('/api/v1/auth/sessions', { params: { query: { user_id: user.id } } })) })
  const revoke = useMutation({
    mutationFn: (id: string) => call(api.DELETE('/api/v1/auth/sessions/{id}', { params: { path: { id } } })),
    onSuccess: () => qc.invalidateQueries({ queryKey: sessionsKey }),
  })
  const list = sessions.data ?? []

  return (
    <div className="stack">
      <p className="muted small">@{user.username}</p>
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault()
          save.mutate()
        }}
      >
        <label>
          Name
          <input required maxLength={100} value={name} onChange={(e) => setName(e.target.value)} />
        </label>
        <label>
          Email <span className="muted">(optional, for single sign-on)</span>
          <input type="email" value={email} onChange={(e) => setEmail(e.target.value)} />
        </label>
        <label className="check">
          <input type="checkbox" checked={admin} onChange={(e) => setAdmin(e.target.checked)} />
          Admin (can add people and change settings)
        </label>
        <label>
          New password <span className="muted">(leave blank to keep theirs; signs them out everywhere)</span>
          <input type="password" autoComplete="new-password" minLength={8} value={password} onChange={(e) => setPassword(e.target.value)} />
        </label>
        {save.isError && <p className="error">{describe(save.error)}</p>}
        <button type="submit" className="primary" disabled={save.isPending}>
          Save
        </button>
      </form>

      <h3>Signed in on</h3>
      {sessions.isError && <p className="error">{describe(sessions.error)}</p>}
      {sessions.isSuccess && list.length === 0 && <p className="muted">Not signed in anywhere.</p>}
      <ul className="list">
        {list.map((s) => (
          <li key={s.id}>
            <div>
              <strong>{deviceName(s)}</strong>
              <div className="muted small">Last used {new Date(s.last_used_at).toLocaleString()}</div>
            </div>
            <button onClick={() => revoke.mutate(s.id)} disabled={revoke.isPending}>
              Sign out
            </button>
          </li>
        ))}
      </ul>

      {toggle.isError && <p className="error">{describe(toggle.error)}</p>}
      {user.disabled ? (
        <button onClick={() => toggle.mutate(false)} disabled={toggle.isPending}>
          Enable
        </button>
      ) : (
        <button
          className="danger"
          onClick={() => window.confirm(`Disable ${user.display_name}? They’ll be signed out and can’t sign in until enabled again.`) && toggle.mutate(true)}
          disabled={toggle.isPending}
        >
          Disable
        </button>
      )}
    </div>
  )
}
