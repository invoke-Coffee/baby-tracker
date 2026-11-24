import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router'
import { expect, it, vi } from 'vitest'
import Login from './Login'

it('has the attributes password managers look for', () => {
  vi.stubGlobal('fetch', vi.fn(() => new Promise(() => {})))
  render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter>
        <Login />
      </MemoryRouter>
    </QueryClientProvider>,
  )
  const user = screen.getByLabelText('Username')
  const pw = screen.getByLabelText('Password')
  expect(user).toHaveAttribute('autocomplete', 'username')
  expect(user).toHaveAttribute('name', 'username')
  expect(pw).toHaveAttribute('type', 'password')
  expect(pw).toHaveAttribute('autocomplete', 'current-password')
  expect(pw.closest('form')).toHaveAttribute('method', 'post')
  expect(screen.getByRole('button', { name: 'Sign in' })).toHaveAttribute('type', 'submit')
})
