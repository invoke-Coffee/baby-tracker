import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { lazy, Suspense, type ReactNode } from 'react'
import { BrowserRouter, Route, Routes } from 'react-router'
import type { User } from './api'
import { RequireAuth } from './auth'
import { Layout } from './components/Layout'
import Home from './pages/Home'
import Login from './pages/Login'
import Settings from './pages/Settings'
import Timeline from './pages/Timeline'
import { ToastProvider } from './toast'

// Recharts is big: load it only when Trends opens.
const Trends = lazy(() => import('./pages/Trends'))
const Health = lazy(() => import('./pages/Health'))
const Visit = lazy(() => import('./pages/Visit'))
const Summary = lazy(() => import('./pages/Summary'))
const Stash = lazy(() => import('./pages/Stash'))
const Milestones = lazy(() => import('./pages/Milestones'))
const TestTypePage = lazy(() => import('./pages/TestTypePage'))

const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: 1, refetchOnWindowFocus: true } },
})

const signedIn = (page: (me: User) => ReactNode) => <RequireAuth>{(me) => <Layout>{page(me)}</Layout>}</RequireAuth>

export default function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <ToastProvider>
        <BrowserRouter>
          <Routes>
            <Route path="/login" element={<Login />} />
            <Route path="/timeline" element={signedIn(() => <Timeline />)} />
            <Route
              path="/trends"
              element={signedIn(() => (
                <Suspense fallback={<p className="center muted">Loading…</p>}>
                  <Trends />
                </Suspense>
              ))}
            />
            <Route
              path="/health"
              element={signedIn(() => (
                <Suspense fallback={<p className="center muted">Loading…</p>}>
                  <Health />
                </Suspense>
              ))}
            />
            <Route
              path="/health/summary"
              element={signedIn(() => (
                <Suspense fallback={<p className="center muted">Loading…</p>}>
                  <Summary />
                </Suspense>
              ))}
            />
            <Route
              path="/health/milestones"
              element={signedIn(() => (
                <Suspense fallback={<p className="center muted">Loading…</p>}>
                  <Milestones />
                </Suspense>
              ))}
            />
            <Route
              path="/stash"
              element={signedIn(() => (
                <Suspense fallback={<p className="center muted">Loading…</p>}>
                  <Stash />
                </Suspense>
              ))}
            />
            <Route
              path="/health/visits/:id"
              element={signedIn(() => (
                <Suspense fallback={<p className="center muted">Loading…</p>}>
                  <Visit />
                </Suspense>
              ))}
            />
            <Route
              path="/health/tests/:typeId"
              element={signedIn(() => (
                <Suspense fallback={<p className="center muted">Loading…</p>}>
                  <TestTypePage />
                </Suspense>
              ))}
            />
            <Route path="/settings" element={signedIn((me) => <Settings me={me} />)} />
            <Route path="*" element={signedIn((me) => <Home me={me} />)} />
          </Routes>
        </BrowserRouter>
      </ToastProvider>
    </QueryClientProvider>
  )
}
