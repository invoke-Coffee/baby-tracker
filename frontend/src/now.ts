import { useEffect, useState } from 'react'

/** The time, refreshed every 30 s so "x min ago" and "next dose after" stay true. */
export function useNow(every = 30_000) {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), every)
    return () => clearInterval(t)
  }, [every])
  return now
}
