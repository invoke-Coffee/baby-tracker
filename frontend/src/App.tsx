import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { BrowserRouter, Route, Routes } from 'react-router'
import type { User } from './api'
import { RequireAuth } from './auth'
import { Layout } from './components/Layout'
import Home from './pages/Home'
import Login from './pages/Login'
import Settings from './pages/Settings'
import Timeline from './pages/Timeline'
import { ToastProvider } from './toast'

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
            <Route path="/settings" element={signedIn((me) => <Settings me={me} />)} />
            <Route path="*" element={signedIn((me) => <Home me={me} />)} />
          </Routes>
        </BrowserRouter>
      </ToastProvider>
    </QueryClientProvider>
  )
}
