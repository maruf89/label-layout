import { useEffect } from 'react'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { subscribe } from './subscribe'

/** Calls `onDrop` with the dropped file paths and `onHover` while files are dragged over the window. */
export function useFileDrop(onDrop: (paths: string[]) => void, onHover: (over: boolean) => void) {
  useEffect(() => subscribe(() => {
    try {
      return getCurrentWebview().onDragDropEvent((e) => {
        const p = e.payload
        if (p.type === 'enter' || p.type === 'over') onHover(true)
        else if (p.type === 'drop') { onHover(false); onDrop(p.paths) }
        else onHover(false)
      })
    } catch { return Promise.reject(new Error('not in Tauri')) }
  }), [onDrop, onHover])
}
