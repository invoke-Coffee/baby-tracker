import { describe as suite, expect, it } from 'vitest'
import { ApiError, describe } from './api'

suite('ApiError', () => {
  it('reads the server error shape', () => {
    const e = new ApiError(429, { error: { code: 'login_throttled', message: 'x', details: { retry_after_seconds: 4 } } })
    expect(e.code).toBe('login_throttled')
    expect(e.retryAfter).toBe(4)
    expect(describe(e)).toBe('Too many tries. Wait 4 seconds and try again.')
  })

  it('collects field messages', () => {
    const e = new ApiError(422, {
      error: { code: 'validation_failed', message: 'x', details: { fields: { password: 'at least 8 characters' } } },
    })
    expect(e.fields.password).toBe('at least 8 characters')
  })

  it('treats non-API failures as connection problems', () => {
    expect(describe(new TypeError('fetch failed'))).toMatch(/reach the server/)
  })
})
