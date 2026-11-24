import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import { ToastCtx as Ctx, type Toast } from './toast-context'

/**
 * One toast at a time, 5 s (8 s when it offers choices), announced politely.
 * The slot is a manual popover, so it sits in the top layer above an open sheet.
 */
export function ToastProvider({ children }: { children: ReactNode }) {
  const [toast, setToast] = useState<Toast | null>(null)
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const slot = useRef<HTMLDivElement>(null)
  const show = useCallback((t: Toast) => {
    clearTimeout(timer.current)
    setToast(t)
    timer.current = setTimeout(() => setToast(null), (t.actions?.length ?? 0) > 1 ? 8000 : 5000)
  }, [])
  useEffect(() => {
    const el = slot.current
    if (!el?.showPopover) return // older browsers: a plain fixed element
    try {
      // Always open (it's empty between toasts, so the live region stays in the
      // tree); re-shown on each toast so it's the newest thing in the top layer.
      if (el.matches(':popover-open')) el.hidePopover()
      el.showPopover()
    } catch {
      /* not connected yet */
    }
  }, [toast])
  return (
    <Ctx.Provider value={show}>
      {children}
      <div ref={slot} popover="manual" className="toast-slot" role="status" aria-live="polite">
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
