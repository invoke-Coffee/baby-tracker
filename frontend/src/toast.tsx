import { useCallback, useRef, useState, type ReactNode } from 'react'
import { ToastCtx as Ctx, type Toast } from './toast-context'

/** One toast at a time, 5 s (8 s when it offers choices), announced politely. */
export function ToastProvider({ children }: { children: ReactNode }) {
  const [toast, setToast] = useState<Toast | null>(null)
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const show = useCallback((t: Toast) => {
    clearTimeout(timer.current)
    setToast(t)
    timer.current = setTimeout(() => setToast(null), (t.actions?.length ?? 0) > 1 ? 8000 : 5000)
  }, [])
  return (
    <Ctx.Provider value={show}>
      {children}
      <div className="toast-slot" role="status" aria-live="polite">
        {toast && (
          <div className="toast">
            <span>{toast.message}</span>
            {toast.actions?.map((a) => (
              <button
                key={a.label}
                onClick={() => {
                  a.run()
                  setToast(null)
                }}
              >
                {a.label}
              </button>
            ))}
          </div>
        )}
      </div>
    </Ctx.Provider>
  )
}
