import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { api, call, describe } from '../api'
import { useAuthMethods } from '../auth-methods'
import { creationOptions, deviceName, passkeyProblem, passkeysSupported, registrationJson } from '../passkey'
import { since } from '../time'

const day = (iso: string) => new Date(iso).toLocaleDateString([], { dateStyle: 'medium' })

/** Your passkeys: sign in with the phone's face or fingerprint unlock instead of the password. */
export function PasskeysSettings() {
  const qc = useQueryClient()
  const methods = useAuthMethods()
  const list = useQuery({ queryKey: ['passkeys'], queryFn: () => call(api.GET('/api/v1/auth/passkeys')), enabled: !!methods.data?.passkeys })
  const [name, setName] = useState(() => deviceName(navigator.userAgent))
  const refresh = () => qc.invalidateQueries({ queryKey: ['passkeys'] })
  const add = useMutation({
    mutationFn: async () => {
      const ch = await call(api.POST('/api/v1/auth/passkeys/register/start', { body: { name } }))
      const cred = (await navigator.credentials.create({ publicKey: creationOptions(ch.options) })) as PublicKeyCredential | null
      if (!cred) throw new DOMException('no credential', 'NotAllowedError')
      return call(api.POST('/api/v1/auth/passkeys/register/finish', { body: { challenge_id: ch.challenge_id, credential: registrationJson(cred) } }))
    },
    onSuccess: refresh,
  })
  const remove = useMutation({
    mutationFn: (id: string) => call(api.DELETE('/api/v1/auth/passkeys/{id}', { params: { path: { id } } })),
    onSuccess: refresh,
  })
  if (!methods.data?.passkeys) return null
  const keys = list.data ?? []
  return (
    <section className="card" id="passkeys">
      <h2>Passkeys</h2>
      <p className="muted small">
        Sign in with this phone’s face or fingerprint unlock instead of your password. The passkey is kept by the phone’s password manager (iCloud Keychain or Google
        Password Manager), so it reaches your other devices too. Your password keeps working.
      </p>
      {keys.length > 0 && (
        <ul className="list">
          {keys.map((k) => (
            <li key={k.id}>
              <div>
                <strong>{k.name}</strong>
                <div className="muted small">
                  Added {day(k.created_at)} · {k.last_used_at ? `last used ${since(k.last_used_at)} ago` : 'not used yet'}
                </div>
              </div>
              <button onClick={() => remove.mutate(k.id)} disabled={remove.isPending} aria-label={`Remove passkey ${k.name}`}>
                Remove
              </button>
            </li>
          ))}
        </ul>
      )}
      {passkeysSupported() ? (
        <form
          className="row-form"
          onSubmit={(e) => {
            e.preventDefault()
            add.mutate()
          }}
        >
          <label>
            Name
            <input required maxLength={60} value={name} onChange={(e) => setName(e.target.value)} />
          </label>
          <button type="submit" className="primary" disabled={add.isPending || !name.trim()}>
            {add.isPending ? 'Waiting for the phone…' : 'Add a passkey'}
          </button>
        </form>
      ) : (
        <p className="muted small">This browser can’t make passkeys.</p>
      )}
      {add.isError && (
        <p role="alert" className="error">
          {passkeyProblem(add.error) ?? describe(add.error)}
        </p>
      )}
      {keys.length > 0 && <p className="muted small">Removing one here stops it signing in. Delete it from the phone’s password manager too.</p>}
    </section>
  )
}
