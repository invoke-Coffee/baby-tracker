// WebAuthn options and answers as JSON, binary fields in base64url, the way
// webauthn-rs reads and writes them. (PublicKeyCredential.parse*FromJSON does
// this too, but not on every phone the household has.)

type Json = Record<string, unknown>

export function fromB64url(s: string): ArrayBuffer {
  const b = atob(s.replace(/-/g, '+').replace(/_/g, '/').replace(/=+$/, '').padEnd(Math.ceil(s.length / 4) * 4, '='))
  const out = new Uint8Array(b.length)
  for (let i = 0; i < b.length; i++) out[i] = b.charCodeAt(i)
  return out.buffer
}

export function toB64url(buf: ArrayBuffer | ArrayBufferView): string {
  const bytes = buf instanceof ArrayBuffer ? new Uint8Array(buf) : new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength)
  let s = ''
  for (const b of bytes) s += String.fromCharCode(b)
  return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}

/** Drop nulls: the browser rejects `null` where a field may only be left out. */
function clean<V>(v: V): V {
  if (Array.isArray(v)) return v.map(clean) as V
  if (v && typeof v === 'object' && !(v instanceof ArrayBuffer))
    return Object.fromEntries(Object.entries(v).filter(([, x]) => x != null).map(([k, x]) => [k, clean(x)])) as V
  return v
}

const ids = (list: unknown) => (list as { id: string }[] | undefined)?.map((c) => ({ ...c, id: fromB64url(c.id) }))

export function creationOptions(options: unknown): PublicKeyCredentialCreationOptions {
  const pk = clean((options as Json).publicKey as Json)
  const user = pk.user as Json
  return {
    ...pk,
    challenge: fromB64url(pk.challenge as string),
    user: { ...user, id: fromB64url(user.id as string) },
    excludeCredentials: ids(pk.excludeCredentials),
  } as unknown as PublicKeyCredentialCreationOptions
}

export function requestOptions(options: unknown): PublicKeyCredentialRequestOptions {
  const pk = clean((options as Json).publicKey as Json)
  return { ...pk, challenge: fromB64url(pk.challenge as string), allowCredentials: ids(pk.allowCredentials) } as unknown as PublicKeyCredentialRequestOptions
}

export function registrationJson(c: PublicKeyCredential) {
  const r = c.response as AuthenticatorAttestationResponse
  return {
    id: c.id,
    rawId: toB64url(c.rawId),
    type: c.type,
    response: { attestationObject: toB64url(r.attestationObject), clientDataJSON: toB64url(r.clientDataJSON), transports: r.getTransports?.() },
    extensions: c.getClientExtensionResults(),
  }
}

export function assertionJson(c: PublicKeyCredential) {
  const r = c.response as AuthenticatorAssertionResponse
  return {
    id: c.id,
    rawId: toB64url(c.rawId),
    type: c.type,
    response: {
      authenticatorData: toB64url(r.authenticatorData),
      clientDataJSON: toB64url(r.clientDataJSON),
      signature: toB64url(r.signature),
      userHandle: r.userHandle ? toB64url(r.userHandle) : null,
    },
    extensions: c.getClientExtensionResults(),
  }
}

/** A name for a new passkey, from the browser's description of itself. */
export function deviceName(ua: string): string {
  if (/iPhone/.test(ua)) return 'iPhone'
  if (/iPad/.test(ua)) return 'iPad'
  if (/Android/.test(ua)) return 'Android phone'
  if (/Macintosh/.test(ua)) return 'Mac'
  if (/Windows/.test(ua)) return 'Windows computer'
  if (/Linux/.test(ua)) return 'Linux computer'
  return 'This device'
}

/** Words for the browser's own refusals; `undefined` for anything else. */
export function passkeyProblem(e: unknown): string | undefined {
  const name = e instanceof DOMException ? e.name : undefined
  if (name === 'NotAllowedError') return 'Cancelled, or the passkey wasn’t available.'
  if (name === 'InvalidStateError') return 'This device already has a passkey for you.'
  if (name === 'SecurityError') return 'Passkeys need the app’s real address over HTTPS.'
  return undefined
}

export const passkeysSupported = () => typeof window !== 'undefined' && 'PublicKeyCredential' in window && !!navigator.credentials
