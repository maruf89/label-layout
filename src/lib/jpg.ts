import * as pdfjs from 'pdfjs-dist/legacy/build/pdf.mjs'
import workerUrl from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url'

pdfjs.GlobalWorkerOptions.workerSrc = workerUrl

/** Stamps the resolution into a JFIF header; without it a print program guesses the size. */
export function setJpegDpi(jpg: Uint8Array, dpi: number): Uint8Array {
  if (String.fromCharCode(...jpg.subarray(6, 10)) !== 'JFIF') throw new Error('The JPG has no header to record its resolution in.')
  const out = jpg.slice()
  out.set([1, dpi >> 8, dpi & 255, dpi >> 8, dpi & 255], 13)
  return out
}

/** Renders the first `pages` pages of an exported PDF to JPGs at `dpi`, handing each to `save` in turn. */
export async function pdfToJpgs(data: ArrayBuffer, pages: number, save: (jpg: Uint8Array, page: number) => Promise<void>, dpi = 300) {
  const doc = await pdfjs.getDocument({ data: new Uint8Array(data) }).promise
  try {
    for (let n = 1; n <= pages; n++) {
      const page = await doc.getPage(n)
      const viewport = page.getViewport({ scale: dpi / 72 })
      const canvas = document.createElement('canvas')
      canvas.width = Math.round(viewport.width)
      canvas.height = Math.round(viewport.height)
      const ctx = canvas.getContext('2d')!
      ctx.fillStyle = '#fff'
      ctx.fillRect(0, 0, canvas.width, canvas.height)
      await page.render({ canvasContext: ctx, viewport, intent: 'print' }).promise
      const blob: Blob = await new Promise((res, rej) => canvas.toBlob((b) => (b ? res(b) : rej(new Error('JPG encoding failed.'))), 'image/jpeg', 0.95))
      await save(setJpegDpi(new Uint8Array(await blob.arrayBuffer()), dpi), n)
    }
  } finally {
    void doc.destroy()
  }
}
