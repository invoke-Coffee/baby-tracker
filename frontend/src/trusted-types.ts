// The CSP sets `require-trusted-types-for 'script'` and allows one policy,
// `default`. Only same-origin script URLs (the service worker) get through;
// HTML and inline script strings are refused.
type TTFactory = {
  createPolicy(name: string, rules: { createScriptURL?: (url: string) => string }): unknown
}

const tt = (globalThis as { trustedTypes?: TTFactory }).trustedTypes
if (tt) {
  tt.createPolicy('default', {
    createScriptURL(url) {
      if (new URL(url, location.href).origin === location.origin) return url
      throw new TypeError(`blocked script URL: ${url}`)
    },
  })
}
