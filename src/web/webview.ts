// Web version: replaces `@tauri-apps/api/webview` with the browser's own drag and drop.
import { upload } from './upload'

type DropEvent = { payload: { type: 'over' | 'leave' } | { type: 'drop'; paths: string[] } }

export const getCurrentWebview = () => ({
  async onDragDropEvent(handler: (e: DropEvent) => void) {
    const files = (e: DragEvent) => !!e.dataTransfer?.types.includes('Files')
    const over = (e: DragEvent) => { if (files(e)) { e.preventDefault(); handler({ payload: { type: 'over' } }) } }
    const leave = (e: DragEvent) => { if (!e.relatedTarget) handler({ payload: { type: 'leave' } }) }
    const drop = (e: DragEvent) => {
      if (!files(e)) return
      e.preventDefault() // otherwise the browser opens the PDF instead
      const dropped = [...(e.dataTransfer?.files ?? [])]
      handler({ payload: { type: 'leave' } })
      void upload(dropped).then((paths) => { if (paths.length) handler({ payload: { type: 'drop', paths } }) })
    }
    window.addEventListener('dragover', over)
    window.addEventListener('dragleave', leave)
    window.addEventListener('drop', drop)
    return () => {
      window.removeEventListener('dragover', over)
      window.removeEventListener('dragleave', leave)
      window.removeEventListener('drop', drop)
    }
  },
})
