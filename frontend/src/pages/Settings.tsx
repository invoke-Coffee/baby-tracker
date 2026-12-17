import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useState, type FormEvent } from 'react'
import { useNavigate } from 'react-router'
import { api, call, describe, type User } from '../api'
import { deviceName } from '../device'
import { ChildrenSettings } from '../components/ChildrenSettings'
import { PersonSheet } from '../components/PersonSheet'
import { DeviceSettings } from '../components/DeviceSettings'
import { HouseholdSettings } from '../components/HouseholdSettings'
import { MedicationsSettings } from '../components/MedicationsSettings'
import { TestTypesSettings } from '../components/TestTypesSettings'
import { ExportSettings } from '../components/ExportSettings'
import { OidcSettings } from '../components/OidcSettings'
import { PasskeysSettings } from '../components/PasskeysSettings'
import { RecentlyDeleted } from '../components/RecentlyDeleted'
import { meKey } from '../me'

export default function Settings({ me }: { me: User }) {
  return (
    <main className="page">
      <h1>Settings</h1>
      <ChildrenSettings me={me} />
      <MedicationsSettings />
      <TestTypesSettings />
      <ExportSettings />
      <HouseholdSettings me={me} />
      <DeviceSettings />
      <Account me={me} />
      <Password me={me} />
      <PasskeysSettings />
      <OidcSettings />
      <Sessions />
      {me.is_admin && <Users me={me} />}
      <RecentlyDeleted />
      <SignOut />
    </main>
  )
}

function Account({ me }: { me: User }) {
  const qc = useQueryClient()
  const [name, setName] = useState(me.display_name)
  const [email, setEmail] = useState(me.email ?? '')
  const save = useMutation({
    mutationFn: () =>
      call(
        api.PATCH('/api/v1/users/{id}', {
          params: { path: { id: me.id } },
          body: { display_name: name, email: email.trim() === '' ? null : email.trim() },
        }),
      ),
    onSuccess: (u) => {
      qc.setQueryData(meKey, u)
      // The household list shows names too.
      qc.invalidateQueries({ queryKey: ['users'] })
    },
  })
  return (
    <section className="card">
      <h2>Account</h2>
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault()
          save.mutate()
        }}
      >
        <label>
          Name
          <input name="name" autoComplete="name" required value={name} onChange={(e) => setName(e.target.value)} />
        </label>
        <label>
          Email <span className="muted">(optional, for single sign-on later)</span>
          <input name="email" type="email" autoComplete="email" value={email} onChange={(e) => setEmail(e.target.value)} />
        </label>
        <Status m={save} ok="Saved." />
        <button type="submit" disabled={save.isPending}>
          Save
        </button>
      </form>
    </section>
  )
}

function Password({ me }: { me: User }) {
  const qc = useQueryClient()
  const [current, setCurrent] = useState('')
  const [next, setNext] = useState('')
  const change = useMutation({
    mutationFn: () =>
      call(
        api.PATCH('/api/v1/users/{id}', {
          params: { path: { id: me.id } },
          body: { password: next, current_password: current },
        }),
      ),
    onSuccess: () => {
      setCurrent('')
      setNext('')
      qc.invalidateQueries({ queryKey: ['sessions'] })
    },
  })
  return (
    <section className="card">
      <h2>Password</h2>
      <form
        className="stack"
        onSubmit={(e: FormEvent) => {
          e.preventDefault()
          change.mutate()
        }}
      >
        {/* Lets password managers tie the new password to this account. */}
        <input type="text" name="username" autoComplete="username" value={me.username} readOnly hidden />
        <label>
          Current password
          <input
            name="current-password"
            type="password"
            autoComplete="current-password"
            required
            value={current}
            onChange={(e) => setCurrent(e.target.value)}
          />
        </label>
        <label>
          New password <span className="muted">(at least 8 characters)</span>
          <input
            name="new-password"
            type="password"
            autoComplete="new-password"
            minLength={8}
            required
            value={next}
            onChange={(e) => setNext(e.target.value)}
          />
        </label>
        <Status m={change} ok="Password changed. Your other devices are signed out." />
        <button type="submit" disabled={change.isPending}>
          Change password
        </button>
      </form>
    </section>
  )
}

function Sessions() {
  const qc = useQueryClient()
  const sessions = useQuery({ queryKey: ['sessions'], queryFn: () => call(api.GET('/api/v1/auth/sessions')) })
  const refresh = () => qc.invalidateQueries({ queryKey: ['sessions'] })
  const revoke = useMutation({
    mutationFn: (id: string) => call(api.DELETE('/api/v1/auth/sessions/{id}', { params: { path: { id } } })),
    onSuccess: refresh,
  })
  const others = useMutation({ mutationFn: () => call(api.POST('/api/v1/auth/sessions/revoke-others')), onSuccess: refresh })
  const list = sessions.data ?? []
  return (
    <section className="card">
      <h2>Signed-in devices</h2>
      {sessions.isError && <p className="error">{describe(sessions.error)}</p>}
      <ul className="list">
        {list.map((s) => (
          <li key={s.id}>
            <div>
              <strong>{deviceName(s)}</strong>
              {s.current && <span className="tag">This device</span>}
              <div className="muted small">
                Last used {new Date(s.last_used_at).toLocaleString()} {s.ip && `· ${s.ip}`}
              </div>
            </div>
            {!s.current && (
              <button onClick={() => revoke.mutate(s.id)} disabled={revoke.isPending}>
                Sign out
              </button>
            )}
          </li>
        ))}
      </ul>
      {list.length > 1 && (
        <button onClick={() => others.mutate()} disabled={others.isPending}>
          Sign out everywhere else
        </button>
      )}
    </section>
  )
}

function Users({ me }: { me: User }) {
  const qc = useQueryClient()
  const [editing, setEditing] = useState<User | null>(null)
  const users = useQuery({ queryKey: ['users'], queryFn: () => call(api.GET('/api/v1/users')) })
  const [form, setForm] = useState({ username: '', display_name: '', password: '', is_admin: false })
  const add = useMutation({
    mutationFn: () => call(api.POST('/api/v1/users', { body: form })),
    onSuccess: () => {
      setForm({ username: '', display_name: '', password: '', is_admin: false })
      qc.invalidateQueries({ queryKey: ['users'] })
    },
  })
  return (
    <section className="card">
      <h2>Household</h2>
      <ul className="list">
        {(users.data ?? []).map((u) => (
          <li key={u.id}>
            <div>
              <strong>{u.display_name}</strong> <span className="muted">@{u.username}</span>
              {u.is_admin && <span className="tag">Admin</span>}
              {u.disabled && <span className="tag">Disabled</span>}
            </div>
            {u.id !== me.id && (
              <button aria-label={`Edit ${u.display_name}`} onClick={() => setEditing(u)}>
                Edit
              </button>
            )}
          </li>
        ))}
      </ul>
      <PersonSheet user={editing} onClose={() => setEditing(null)} />
      <h3>Add someone</h3>
      <form
        className="stack"
        autoComplete="off"
        onSubmit={(e) => {
          e.preventDefault()
          add.mutate()
        }}
      >
        <label>
          Username
          <input
            name="new-username"
            autoComplete="off"
            autoCapitalize="none"
            required
            pattern="[a-z0-9._\-]{1,64}"
            value={form.username}
            onChange={(e) => setForm({ ...form, username: e.target.value.toLowerCase() })}
          />
        </label>
        <label>
          Name
          <input required value={form.display_name} onChange={(e) => setForm({ ...form, display_name: e.target.value })} />
        </label>
        <label>
          First password <span className="muted">(they can change it)</span>
          <input
            type="password"
            autoComplete="new-password"
            minLength={8}
            required
            value={form.password}
            onChange={(e) => setForm({ ...form, password: e.target.value })}
          />
        </label>
        <label className="check">
          <input type="checkbox" checked={form.is_admin} onChange={(e) => setForm({ ...form, is_admin: e.target.checked })} />
          Admin (can add people and change settings)
        </label>
        <Status m={add} ok="Added." />
        <button type="submit" disabled={add.isPending}>
          Add
        </button>
      </form>
    </section>
  )
}

function SignOut() {
  const qc = useQueryClient()
  const navigate = useNavigate()
  const out = useMutation({
    mutationFn: () => call(api.POST('/api/v1/auth/logout')),
    onSettled: () => {
      qc.clear()
      qc.setQueryData(meKey, null)
      navigate('/login', { replace: true })
    },
  })
  return (
    <button className="danger" onClick={() => out.mutate()} disabled={out.isPending}>
      Sign out
    </button>
  )
}

function Status({ m, ok }: { m: { isError: boolean; isSuccess: boolean; error: unknown }; ok: string }) {
  if (m.isError)
    return (
      <p role="alert" className="error">
        {describe(m.error)}
      </p>
    )
  if (m.isSuccess)
    return (
      <p role="status" className="ok">
        {ok}
      </p>
    )
  return null
}
