import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { BrowserRouter, Route, Routes } from 'react-router'
import { RequireAuth } from './auth'
import Home from './pages/Home'
import Login from './pages/Login'
import Settings from './pages/Settings'

const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: 1, refetchOnWindowFocus: true } },
})

export default function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <BrowserRouter>
        <Routes>
          <Route path="/login" element={<Login />} />
          <Route path="/settings" element={<RequireAuth>{(me) => <Settings me={me} />}</RequireAuth>} />
          <Route path="*" element={<RequireAuth>{(me) => <Home me={me} />}</RequireAuth>} />
        </Routes>
      </BrowserRouter>
    </QueryClientProvider>
  )
}
