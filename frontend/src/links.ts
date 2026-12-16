/** A link's host for display, or the link itself if it won't parse. */
export function linkHost(url: string): string {
  try {
    return new URL(url).hostname || url
  } catch {
    return url
  }
}
