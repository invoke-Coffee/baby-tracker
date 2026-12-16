/** "Vitamin B12" → "vitamin_b12": a key for a custom test type or reading. */
export function slug(s: string): string {
  return s
    .normalize('NFKD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '_')
    .replace(/^_+|_+$/g, '')
    .slice(0, 50)
}

/** A key from `name` that isn't in `taken`: `test` for a name with no Latin letters, then `_2`, `_3`… */
export function uniqueKey(name: string, taken: readonly string[]): string {
  const base = slug(name) || 'test'
  if (!taken.includes(base)) return base
  for (let n = 2; ; n++) {
    const k = `${base.slice(0, 45)}_${n}`
    if (!taken.includes(k)) return k
  }
}
