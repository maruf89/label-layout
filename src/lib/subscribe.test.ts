import { describe, expect, it, vi } from 'vitest'
import { subscribe } from './subscribe'

/** A fake of Tauri's async `listen`: resolves later with an unlisten function. */
function fakeListener() {
  const active = new Set<number>()
  let n = 0
  const register = () => {
    const id = ++n
    return new Promise<() => void>((resolve) => {
      setTimeout(() => { active.add(id); resolve(() => active.delete(id)) }, 5)
    })
  }
  return { active, register }
}

describe('subscribe', () => {
  it('does not leak a listener when cleaned up before registration finishes (React StrictMode)', async () => {
    const { active, register } = fakeListener()
    // StrictMode: mount, unmount, mount again, all within the same tick.
    const first = subscribe(register)
    first()
    const second = subscribe(register)
    await new Promise((r) => setTimeout(r, 30))
    expect(active.size).toBe(1) // one listener means one event per drop, not two
    second()
    expect(active.size).toBe(0)
  })

  it('unlistens normally when cleaned up after registration', async () => {
    const { active, register } = fakeListener()
    const stop = subscribe(register)
    await new Promise((r) => setTimeout(r, 30))
    expect(active.size).toBe(1)
    stop()
    stop() // safe to call twice
    expect(active.size).toBe(0)
  })

  it('ignores a failed registration (not running in Tauri)', async () => {
    const stop = subscribe(() => Promise.reject(new Error('nope')))
    await Promise.resolve()
    expect(() => stop()).not.toThrow()
    const spy = vi.fn()
    subscribe(() => Promise.resolve(spy))()
    await Promise.resolve()
    await Promise.resolve()
    expect(spy).toHaveBeenCalledTimes(1)
  })
})
