import createClient from 'openapi-fetch'
import type { paths } from './api-types'

// Same origin; the session cookie (from iteration 2) goes along by default.
export const api = createClient<paths>({ baseUrl: '/' })
