/**
 * Registers an asynchronous listener and returns a cleanup function that is safe to call at any
 * time, including before the registration has finished. React StrictMode (dev) mounts, unmounts
 * and remounts an effect immediately; a cleanup that only unlistens once the promise has
 * resolved leaves the first listener behind, so every event is then handled twice.
 */
export function subscribe(register: () => Promise<() => void>): () => void {
  let cancelled = false
  let unlisten: (() => void) | undefined
  register().then((u) => {
    if (cancelled) u()
    else unlisten = u
  }).catch(() => { /* not running inside Tauri */ })
  return () => {
    cancelled = true
    unlisten?.()
    unlisten = undefined
  }
}
