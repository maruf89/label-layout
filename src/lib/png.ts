import type { Layout, Settings } from './types'
import { colorFor, effH, effW, labelView, type Label } from '../store'
import { thumbnail } from './thumbs'
import { outlineSegments, printableArea } from './whitespace'

const loadImage = (src: string) =>
  new Promise<HTMLImageElement>((resolve, reject) => {
    const img = new Image()
    img.onload = () => resolve(img)
    img.onerror = () => reject(new Error('Could not decode a label thumbnail.'))
    img.src = src
  })

/**
 * Renders one sheet of the layout to a PNG (labels as raster thumbnails, marks as lines).
 * This is a proof image only; the exported PDF keeps the vector artwork.
 */
export async function renderSheetPng(layout: Layout, labels: Label[], settings: Settings, page: number, pxPerMm = 6): Promise<Uint8Array> {
  const W = settings.sheet.width, H = settings.sheet.height
  const canvas = document.createElement('canvas')
  canvas.width = Math.round(W * pxPerMm)
  canvas.height = Math.round(H * pxPerMm)
  const ctx = canvas.getContext('2d')!
  ctx.scale(pxPerMm, pxPerMm)
  ctx.fillStyle = '#fff'
  ctx.fillRect(0, 0, W, H)
  if (settings.cut.hideInMargins) {
    // Same as the PDF: nothing is drawn outside the printable area.
    const a = printableArea(settings)
    ctx.save(); ctx.beginPath(); ctx.rect(a.x, a.y, a.w, a.h); ctx.clip()
  }

  const imgs = new Map<number, HTMLImageElement>()
  const used = new Set(layout.placements.filter((p) => p.page === page).map((p) => p.labelId))
  for (const l of labels) {
    if (!used.has(l.id)) continue
    try { imgs.set(l.id, await loadImage(await thumbnail(l.path, 1600, labelView(l)))) } catch { /* draw the outline only */ }
  }

  for (const p of layout.placements.filter((q) => q.page === page)) {
    const l = labels.find((x) => x.id === p.labelId)
    if (!l) continue
    const cw = effW(l), ch = effH(l)
    ctx.save()
    // Same transform as the PDF exporter and the preview: 90° clockwise around the cell.
    if (p.rotated) { ctx.translate(p.x + p.w, p.y); ctx.rotate(Math.PI / 2) } else { ctx.translate(p.x, p.y) }
    ctx.beginPath(); ctx.rect(0, 0, cw, ch); ctx.clip()
    const img = imgs.get(l.id)
    if (img) ctx.drawImage(img, (cw - l.detectedW) / 2, (ch - l.detectedH) / 2, l.detectedW, l.detectedH)
    ctx.restore()
    ctx.strokeStyle = colorFor(l.id)
    ctx.globalAlpha = 0.6
    ctx.lineWidth = 0.15
    ctx.setLineDash(p.required ? [] : [1.2, 0.8])
    ctx.strokeRect(p.x, p.y, p.w, p.h)
    ctx.setLineDash([])
    ctx.globalAlpha = 1
  }

  ctx.strokeStyle = settings.cut.color
  ctx.lineWidth = Math.max(settings.cut.thickness, 0.1)
  ctx.lineCap = 'butt'
  if (settings.cut.outline) {
    for (const m of outlineSegments(layout.placements.filter((q) => q.page === page), settings)) {
      ctx.beginPath(); ctx.moveTo(m.x1, m.y1); ctx.lineTo(m.x2, m.y2); ctx.stroke()
    }
  }
  for (const m of layout.marks.filter((q) => q.page === page)) {
    ctx.beginPath(); ctx.moveTo(m.x1, m.y1); ctx.lineTo(m.x2, m.y2); ctx.stroke()
  }

  if (settings.cut.hideInMargins) ctx.restore()
  const blob: Blob = await new Promise((res, rej) => canvas.toBlob((b) => (b ? res(b) : rej(new Error('PNG encoding failed.'))), 'image/png'))
  return new Uint8Array(await blob.arrayBuffer())
}
