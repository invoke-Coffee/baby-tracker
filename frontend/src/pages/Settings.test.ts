import { expect, it } from 'vitest'
import { deviceName } from '../device'

it('names devices from the user agent', () => {
  const iphone = 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1'
  const android = 'Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Mobile Safari/537.36'
  expect(deviceName({ user_agent: iphone })).toBe('Safari on iPhone/iPad')
  expect(deviceName({ user_agent: android })).toBe('Chrome on Android')
  expect(deviceName({ user_agent: null })).toBe('Unknown device')
})
