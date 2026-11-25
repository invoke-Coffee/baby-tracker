import { useEffect, useId, useRef, type ReactNode } from 'react'

/**
 * A bottom sheet on the native <dialog>: focus trap, Esc and backdrop close.
 * While open it holds a history entry, so the back button or gesture closes
 * the sheet instead of leaving the page.
 */
export function Sheet({ open, onClose, title, children }: { open: boolean; onClose: () => void; title: string; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null)
  const id = useId()
  const close = useRef(onClose)
  useEffect(() => {
    close.current = onClose
  })

  useEffect(() => {
    const d = ref.current
    if (!d) return
    if (open && !d.open) d.showModal?.()
    if (!open && d.open) d.close?.()
  }, [open])

  const active = useRef(false)
  useEffect(() => {
    if (!open) return
    active.current = true
    // Keep the router's state; mark the entry as this sheet's (once: React's
    // dev double-run finds it already there).
    if (window.history.state?.sheet !== id) window.history.pushState({ ...window.history.state, sheet: id }, '')
    const onPop = () => close.current()
    window.addEventListener('popstate', onPop)
    return () => {
      active.current = false
      window.removeEventListener('popstate', onPop)
      // Closed some other way (✕, Esc, saved): drop the entry we added,
      // unless it opened again straight away.
      setTimeout(() => {
        if (!active.current && window.history.state?.sheet === id) window.history.back()
      }, 0)
    }
  }, [open, id])

  return (
    <dialog
      ref={ref}
      className="sheet"
      aria-label={title}
      onClose={onClose}
      onClick={(e) => e.target === ref.current && onClose()}
    >
      {open && (
        <div className="sheet-body">
          <header className="sheet-head">
            <h2>{title}</h2>
            <button className="ghost" onClick={onClose} aria-label="Close">
              ✕
            </button>
          </header>
          {children}
        </div>
      )}
    </dialog>
  )
}
