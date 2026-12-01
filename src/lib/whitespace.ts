import type { Margins, Mark, Placement, Settings } from './types'

export const noMargins: Margins = { top: 0, right: 0, bottom: 0, left: 0 }

export const uniform = (v: number): Margins => ({ top: v, right: v, bottom: v, left: v })

/** The same sides after the label is turned 90° clockwise (matches Margins::rotated_cw in Rust). */
export const rotateCw = (m: Margins): Margins => ({ top: m.left, right: m.top, bottom: m.right, left: m.bottom })

export const hasWhitespace = (m: Margins) => m.top > 0 || m.right > 0 || m.bottom > 0 || m.left > 0

/** The common value when all four sides are equal, otherwise null. */
export const commonValue = (m: Margins): number | null =>
  m.top === m.right && m.right === m.bottom && m.bottom === m.left ? m.top : null

/** Mirrors Settings::overhang in Rust: how far this placement may reach into each margin. */
export function overhangFor(ws: Margins, rotated: boolean, limit: Margins | undefined): Margins {
  const w = rotated ? rotateCw(ws) : ws
  const l = limit ?? noMargins
  return {
    top: Math.min(Math.max(w.top, 0), l.top),
    right: Math.min(Math.max(w.right, 0), l.right),
    bottom: Math.min(Math.max(w.bottom, 0), l.bottom),
    left: Math.min(Math.max(w.left, 0), l.left),
  }
}

/** Mirrors the Rust clean-up: each side within the label, opposite sides never exceeding it. */
export function clampWhitespace(m: Margins, w: number, h: number): Margins {
  const pair = (a: number, b: number, size: number): [number, number] => {
    const x = Math.min(Math.max(a, 0), size)
    return [x, Math.min(Math.max(b, 0), Math.max(size - x, 0))]
  }
  const [left, right] = pair(m.left, m.right, w)
  const [top, bottom] = pair(m.top, m.bottom, h)
  return { top, right, bottom, left }
}

export const describeWhitespace = (m: Margins) => {
  if (!hasWhitespace(m)) return 'none'
  const f = (n: number) => String(+n.toFixed(1))
  const c = commonValue(m)
  return c !== null ? `${f(c)} mm` : `${f(m.top)} / ${f(m.right)} / ${f(m.bottom)} / ${f(m.left)} mm`
}

/**
 * Finds the blank border of an artwork thumbnail. `art*` is the artwork's size in mm, `cell*` the
 * size of the label cell it is centred in (they differ when the label size is overridden).
 * Returns null when the picture cannot be trusted. Results are rounded down, with a safety
 * margin, so the white space reported is never larger than what is really blank.
 */
export async function detectWhitespace(
  dataUrl: string, artW: number, artH: number, cellW: number, cellH: number,
): Promise<Margins | null> {
  const img = new Image()
  img.src = dataUrl
  await img.decode()
  const { width: W, height: H } = img
  // The thumbnail is rendered from the PDF's own page box; if its shape does not match the
  // detected size (for example a TrimBox PDF.js ignores) the numbers would be wrong.
  if (Math.abs(W / H - artW / artH) > 0.01 * (artW / artH)) return null
  const canvas = document.createElement('canvas')
  canvas.width = W
  canvas.height = H
  const ctx = canvas.getContext('2d', { willReadFrequently: true })!
  ctx.fillStyle = '#fff'
  ctx.fillRect(0, 0, W, H)
  ctx.drawImage(img, 0, 0)
  const data = ctx.getImageData(0, 0, W, H).data
  const inked = (i: number) => data[i] < 245 || data[i + 1] < 245 || data[i + 2] < 245
  let minX = W, maxX = -1, minY = H, maxY = -1
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      if (inked((y * W + x) * 4)) {
        if (x < minX) minX = x
        if (x > maxX) maxX = x
        if (y < minY) minY = y
        if (y > maxY) maxY = y
      }
    }
  }
  if (maxX < 0) return null // entirely blank
  const pxX = artW / W, pxY = artH / H
  // One pixel of safety, then down to 0.1 mm.
  const down = (v: number) => Math.max(0, Math.floor(Math.max(v, 0) * 10 + 1e-6) / 10)
  const offX = (cellW - artW) / 2, offY = (cellH - artH) / 2
  return clampWhitespace({
    left: down(offX + (minX - 1) * pxX),
    right: down(cellW - offX - (maxX + 2) * pxX),
    top: down(offY + (minY - 1) * pxY),
    bottom: down(cellH - offY - (maxY + 2) * pxY),
  }, cellW, cellH)
}

/** Mirrors Sheet::usable in Rust: inside the page margins (and the printer's area when respected). */
export function printableArea(settings: Settings) {
  const sh = settings.sheet
  const eff = (m: number, p: number) => (sh.respectPrinterArea ? Math.max(m, p) : m)
  const x = eff(sh.margins.left, sh.printerMargins.left)
  const y = eff(sh.margins.top, sh.printerMargins.top)
  const w = Math.max(0, sh.width - x - eff(sh.margins.right, sh.printerMargins.right))
  const h = Math.max(0, sh.height - y - eff(sh.margins.bottom, sh.printerMargins.bottom))
  return { x, y, w, h }
}

/** Mirrors cuts::outlines in Rust: label edges, minus whatever lies in the paper margin. */
export function outlineSegments(placements: Placement[], settings: Settings): Mark[] {
  const area = printableArea(settings)
  const [ax0, ay0, ax1, ay1] = [area.x, area.y, area.x + area.w, area.y + area.h]
  const eps = 1e-6
  const seen = new Set<string>()
  const out: Mark[] = []
  for (const p of placements) {
    const [x0, y0, x1, y1] = [p.x, p.y, p.x + p.w, p.y + p.h]
    const edges: [number, number, number, number][] = [[x0, y0, x1, y0], [x0, y1, x1, y1], [x0, y0, x0, y1], [x1, y0, x1, y1]]
    for (let [a, b, c, d] of edges) {
      if (b === d) {
        if (b < ay0 - eps || b > ay1 + eps) continue
        a = Math.max(a, ax0); c = Math.min(c, ax1)
      } else {
        if (a < ax0 - eps || a > ax1 + eps) continue
        b = Math.max(b, ay0); d = Math.min(d, ay1)
      }
      if ((c - a < eps && d - b < eps) || c < a - eps || d < b - eps) continue
      const key = [p.page, a, b, c, d].map((v) => Math.round(v * 1e4)).join(',')
      if (seen.has(key)) continue
      seen.add(key)
      out.push({ page: p.page, x1: a, y1: b, x2: c, y2: d })
    }
  }
  return out
}
