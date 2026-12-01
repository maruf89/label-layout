import type { Margins, Settings, TemplateOption } from './types'
import { hasWhitespace, rotateCw } from './whitespace'

const num = (v: number) => String(+v.toFixed(3))

export const TRIM_COLOR = '#e6007e'
export const WHITESPACE_COLOR = '#0096d6'
export const BLEED_COLOR = '#8a8f98'

const head = (wMm: number, hMm: number, vb: string, title: string, desc: string) =>
  `<?xml version="1.0" encoding="UTF-8"?>\n` +
  `<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" ` +
  `width="${num(wMm)}mm" height="${num(hMm)}mm" viewBox="${vb}">\n` +
  `  <title>${title}</title>\n  <desc>${desc}</desc>\n`

/** A box with the blank border shaded, plus the dashed border line that marks where artwork may start. */
const whitespaceMarker = (x: number, y: number, w: number, h: number, ws: Margins, idSuffix = '') => {
  const ix = x + ws.left, iy = y + ws.top, iw = w - ws.left - ws.right, ih = h - ws.top - ws.bottom
  return (
    `    <path id="whitespace-zone${idSuffix}" fill="${WHITESPACE_COLOR}" fill-opacity="0.15" fill-rule="evenodd" stroke="none" ` +
    `d="M${num(x)} ${num(y)}h${num(w)}v${num(h)}h${num(-w)}z M${num(ix)} ${num(iy)}h${num(iw)}v${num(ih)}h${num(-iw)}z"/>\n` +
    `    <rect id="whitespace-border${idSuffix}" x="${num(ix)}" y="${num(iy)}" width="${num(iw)}" height="${num(ih)}" fill="none" ` +
    `stroke="${WHITESPACE_COLOR}" stroke-width="0.2" stroke-dasharray="1.2 0.8"/>\n`
  )
}

/**
 * One label at its real size, as an SVG a designer can open and draw on. Units are millimetres
 * (width/height carry `mm`, the viewBox is in mm), so it opens at 100% scale. Guides sit on their
 * own layers: the trim edge, the blank border (shaded zone + dashed line) and the bleed.
 */
export function labelTemplateSvg(width: number, height: number, whitespace: Margins, bleed: number): string {
  const b = Math.max(0, bleed)
  const size = `${num(width)} × ${num(height)} mm`
  const ws = hasWhitespace(whitespace)
  const wsText = ws
    ? `Keep the shaded area blank: ${num(whitespace.top)} mm top, ${num(whitespace.right)} mm right, ${num(whitespace.bottom)} mm bottom, ${num(whitespace.left)} mm left. ` +
      `On the sheet's outer edge this blank border may overlap the paper margin.`
    : 'No blank border was requested.'
  let s = head(width + 2 * b, height + 2 * b, `${num(-b)} ${num(-b)} ${num(width + 2 * b)} ${num(height + 2 * b)}`,
    `Label template ${size}`, `${size}, units in millimetres. ${wsText}${b > 0 ? ` Bleed ${num(b)} mm.` : ''}`)
  s += `  <g id="artwork" inkscape:groupmode="layer" inkscape:label="Artwork (design here)"/>\n`
  if (ws) {
    s += `  <g id="whitespace" inkscape:groupmode="layer" inkscape:label="White space (keep blank)">\n${whitespaceMarker(0, 0, width, height, whitespace)}  </g>\n`
  }
  if (b > 0) {
    s += `  <g id="bleed" inkscape:groupmode="layer" inkscape:label="Bleed">\n` +
      `    <rect x="${num(-b)}" y="${num(-b)}" width="${num(width + 2 * b)}" height="${num(height + 2 * b)}" fill="none" stroke="${BLEED_COLOR}" stroke-width="0.2" stroke-dasharray="0.8 0.8"/>\n  </g>\n`
  }
  s += `  <g id="trim" inkscape:groupmode="layer" inkscape:label="Trim (cut line)">\n` +
    `    <rect x="0" y="0" width="${num(width)}" height="${num(height)}" fill="none" stroke="${TRIM_COLOR}" stroke-width="0.25"/>\n  </g>\n`
  return s + `</svg>\n`
}

/** The whole sheet with every label of the chosen option, for checking the plan. */
export function sheetSvg(o: TemplateOption, settings: Settings, whitespace: Margins): string {
  const { width: W, height: H, margins } = settings.sheet
  const ws = o.rotated ? rotateCw(whitespace) : whitespace
  const showWs = hasWhitespace(whitespace)
  const u = { x: margins.left, y: margins.top, w: W - margins.left - margins.right, h: H - margins.top - margins.bottom }
  let s = head(W, H, `0 0 ${num(W)} ${num(H)}`, `Sheet layout: ${o.perSheet} labels of ${num(o.width)} × ${num(o.height)} mm`,
    `${o.cols} × ${o.rows} labels${o.rotated ? ', each printed turned 90° clockwise' : ''}. Units in millimetres.`)
  s += `  <rect id="paper" x="0" y="0" width="${num(W)}" height="${num(H)}" fill="#fff" stroke="#9aa3af" stroke-width="0.3"/>\n`
  s += `  <rect id="margins" x="${num(u.x)}" y="${num(u.y)}" width="${num(u.w)}" height="${num(u.h)}" fill="none" stroke="#9aa3af" stroke-width="0.2" stroke-dasharray="2 2"/>\n`
  s += `  <g id="labels">\n`
  o.placements.forEach((p, i) => {
    s += `    <g id="label-${i + 1}">\n      <rect x="${num(p.x)}" y="${num(p.y)}" width="${num(p.w)}" height="${num(p.h)}" fill="#6366f1" fill-opacity="0.08" stroke="${TRIM_COLOR}" stroke-width="0.25"/>\n`
    if (showWs) s += whitespaceMarker(p.x, p.y, p.w, p.h, ws, `-${i + 1}`).replace(/^/gm, '    ')
    s += `    </g>\n`
  })
  return s + `  </g>\n</svg>\n`
}

export const templateFileName = (o: Pick<TemplateOption, 'width' | 'height'>) => `label-template-${num(o.width)}x${num(o.height)}mm.svg`
export const sheetFileName = (o: Pick<TemplateOption, 'width' | 'height' | 'perSheet'>) => `sheet-layout-${o.perSheet}x-${num(o.width)}x${num(o.height)}mm.svg`
export const svgDataUrl = (svg: string) => `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`
