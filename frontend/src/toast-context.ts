import { createContext, useContext } from 'react'

export type Toast = { message: string; action?: { label: string; run: () => void } }
export const ToastCtx = createContext<(t: Toast) => void>(() => {})
export const useToast = () => useContext(ToastCtx)
