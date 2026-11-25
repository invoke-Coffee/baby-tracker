import { describe, expect, it } from 'vitest'
import { creationOptions, deviceName, fromB64url, requestOptions, toB64url } from './passkey'

describe('base64url', () => {
  it('round-trips every length, without padding', () => {
    for (let n = 0; n < 40; n++) {
      const bytes = Uint8Array.from({ length: n }, (_, i) => (i * 97 + 251) % 256)
      const s = toB64url(bytes)
      expect(s).not.toMatch(/[+/=]/)
      expect(new Uint8Array(fromB64url(s))).toEqual(bytes)
    }
  })
  it('reads padded input too', () => {
    expect(new Uint8Array(fromB64url('-_8='))).toEqual(new Uint8Array([251, 255]))
  })
})

describe('options', () => {
  it('turns the server’s creation options into what the browser takes', () => {
    const o = creationOptions({
      publicKey: {
        rp: { id: 'baby.test', name: 'Baby Tracker' },
        user: { id: 'AAEC', name: 'sam', displayName: 'Sam' },
        challenge: 'AwQF',
        pubKeyCredParams: [{ type: 'public-key', alg: -7 }],
        excludeCredentials: [{ type: 'public-key', id: 'BgcI' }],
        hints: null,
        authenticatorSelection: { residentKey: 'required', requireResidentKey: true, userVerification: 'required', authenticatorAttachment: null },
      },
    })
    expect(new Uint8Array(o.user.id as ArrayBuffer)).toEqual(new Uint8Array([0, 1, 2]))
    expect(new Uint8Array(o.challenge as ArrayBuffer)).toEqual(new Uint8Array([3, 4, 5]))
    expect(new Uint8Array(o.excludeCredentials![0].id as ArrayBuffer)).toEqual(new Uint8Array([6, 7, 8]))
    expect('hints' in o).toBe(false)
    expect(o.authenticatorSelection).toEqual({ residentKey: 'required', requireResidentKey: true, userVerification: 'required' })
  })
  it('handles request options with no list of keys', () => {
    const o = requestOptions({ publicKey: { challenge: 'AwQF', rpId: 'baby.test', allowCredentials: [], userVerification: 'required' }, mediation: null })
    expect(o.allowCredentials).toEqual([])
    expect(o.rpId).toBe('baby.test')
  })
})

it('names a passkey after the device', () => {
  expect(deviceName('Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)')).toBe('iPhone')
  expect(deviceName('Mozilla/5.0 (Linux; Android 15; Pixel 9)')).toBe('Android phone')
  expect(deviceName('curl/8')).toBe('This device')
})
