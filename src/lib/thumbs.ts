import * as pdfjs from 'pdfjs-dist/legacy/build/pdf.mjs'
import workerUrl from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url'
import { api } from './api'

pdfjs.GlobalWorkerOptions.workerSrc = workerUrl

const cache = new Map<string, Promise<string>>()

/** Which layer and variable text of layered artwork to show; absent = the file as saved. */
export interface LabelView { layer: string | null; texts: Record<string, string>; variableLayers: string[] }

/** Renders page 1 of a local PDF to a PNG data URL (longest side ≈ maxPx). Cached by path and view. */
export function thumbnail(path: string, maxPx = 720, view?: LabelView): Promise<string> {
  const key = `${path}|${maxPx}|${view ? JSON.stringify([view.layer, view.texts, view.variableLayers]) : ''}`
  let p = cache.get(key)
  if (!p) {
    p = render(path, maxPx, view)
    p.catch(() => cache.delete(key))
    cache.set(key, p)
  }
  return p
}

export function forgetThumbnail(path: string) {
  for (const k of [...cache.keys()]) if (k.startsWith(`${path}|`)) cache.delete(k)
}

// With a view the PDF is made by the same code that exports, so the preview shows what prints.
async function render(path: string, maxPx: number, view?: LabelView): Promise<string> {
  const data = new Uint8Array(view ? await api.previewLabel(path, view.layer, view.texts, view.variableLayers) : await api.readPdf(path))
  const doc = await pdfjs.getDocument({ data }).promise
  try {
    const page = await doc.getPage(1)
    const base = page.getViewport({ scale: 1 })
    const scale = maxPx / Math.max(base.width, base.height)
    const vp = page.getViewport({ scale })
    const canvas = document.createElement('canvas')
    canvas.width = Math.max(1, Math.ceil(vp.width))
    canvas.height = Math.max(1, Math.ceil(vp.height))
    const ctx = canvas.getContext('2d')!
    ctx.fillStyle = '#fff'
    ctx.fillRect(0, 0, canvas.width, canvas.height)
    await page.render({ canvasContext: ctx, viewport: vp }).promise
    return canvas.toDataURL('image/png')
  } finally {
    void doc.destroy()
  }
}
