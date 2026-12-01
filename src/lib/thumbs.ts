import * as pdfjs from 'pdfjs-dist/legacy/build/pdf.mjs'
import workerUrl from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url'
import { api } from './api'

pdfjs.GlobalWorkerOptions.workerSrc = workerUrl

const cache = new Map<string, Promise<string>>()

/** Renders page 1 of a local PDF to a PNG data URL (longest side ≈ maxPx). Cached by path. */
export function thumbnail(path: string, maxPx = 720): Promise<string> {
  const key = `${path}|${maxPx}`
  let p = cache.get(key)
  if (!p) {
    p = render(path, maxPx)
    p.catch(() => cache.delete(key))
    cache.set(key, p)
  }
  return p
}

export function forgetThumbnail(path: string) {
  for (const k of [...cache.keys()]) if (k.startsWith(`${path}|`)) cache.delete(k)
}

async function render(path: string, maxPx: number): Promise<string> {
  const data = new Uint8Array(await api.readPdf(path))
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
