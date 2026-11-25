import createClient from 'openapi-fetch'
import type { components, paths } from './api-types'

export type User = components['schemas']['User']
export type SessionInfo = components['schemas']['SessionInfo']
type ErrorBody = components['schemas']['ErrorBody']

// Same origin; the session cookie goes along by default, and the browser
// sends the Origin header the server checks on writes.
export const api = createClient<paths>({ baseUrl: '/' })

export class ApiError extends Error {
  readonly status: number
  readonly code: string
  readonly details: Record<string, unknown>

  constructor(status: number, body: unknown) {
    const err = (body as Partial<ErrorBody> | undefined)?.error
    super(err?.message ?? `request failed (${status})`)
    this.status = status
    this.code = err?.code ?? 'unknown'
    this.details = (err?.details as Record<string, unknown>) ?? {}
  }

  /** Per-field messages from a 422 `validation_failed`. */
  get fields(): Record<string, string> {
    return (this.details.fields as Record<string, string>) ?? {}
  }

  get retryAfter(): number | undefined {
    const s = this.details.retry_after_seconds
    return typeof s === 'number' ? s : undefined
  }
}

/** Unwrap an openapi-fetch result: the data, or throw an ApiError. */
export async function call<T>(p: Promise<{ data?: T; error?: unknown; response: Response }>): Promise<T> {
  const { data, error, response } = await p
  if (!response.ok) throw new ApiError(response.status, error)
  return data as T
}

/** A friendly sentence for an error, for the 3 a.m. reader. */
export function describe(e: unknown): string {
  if (!(e instanceof ApiError)) return 'Can’t reach the server. Check the connection and try again.'
  switch (e.code) {
    case 'invalid_credentials':
      return 'That username or password is wrong.'
    case 'passkey_failed':
      return 'That passkey wasn’t accepted. Try again, or sign in with your password.'
    case 'passkey_exists':
      return 'That passkey is added already.'
    case 'password_disabled':
      return 'Password sign-in is turned off here. Use the sign-in button below.'
    case 'oidc_unavailable':
      return 'The sign-in provider can’t be reached right now.'
    case 'last_sign_in_method':
      return 'This is your only way to sign in. Add a password or a passkey first.'
    case 'login_throttled':
    case 'too_many_requests':
      return `Too many tries. Wait ${e.retryAfter ?? 'a few'} seconds and try again.`
    case 'validation_failed':
      return Object.values(e.fields).join(' ') || e.message
    default:
      return e.message
  }
}

/** For paths built at run time (generic delete/restore across record types). */
export async function send<T = unknown>(method: string, path: string, body?: unknown): Promise<T> {
  const res = await fetch(path, {
    method,
    credentials: 'same-origin',
    headers: body === undefined ? {} : { 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  const text = await res.text()
  const json = text ? JSON.parse(text) : undefined
  if (!res.ok) throw new ApiError(res.status, json)
  return json as T
}

/** POST a multipart form (an upload). */
export async function sendForm<T = unknown>(path: string, form: FormData): Promise<T> {
  const res = await fetch(path, { method: 'POST', credentials: 'same-origin', body: form })
  const text = await res.text()
  let json: unknown
  try {
    json = text ? JSON.parse(text) : undefined
  } catch {
    json = undefined
  }
  if (!res.ok) throw new ApiError(res.status, json)
  return json as T
}
