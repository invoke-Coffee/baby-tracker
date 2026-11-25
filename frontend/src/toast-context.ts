import { createContext, useContext } from 'react'

export type ToastAction = { label: string; run: () => void }
export type Toast = { message: string; actions?: ToastAction[] }
export const ToastCtx = createContext<(t: Toast) => void>(() => {})
export const useToast = () => useContext(ToastCtx)
