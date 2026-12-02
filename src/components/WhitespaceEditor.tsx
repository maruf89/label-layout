import { useEffect, useRef, useState } from 'react'
import { thumbnail, type LabelView } from '../lib/thumbs'
import type { Margins } from '../lib/types'
import { clampWhitespace, commonValue, detectWhitespace, hasWhitespace, noMargins } from '../lib/whitespace'
import { Button, NumField } from './ui'

type Side = keyof Margins
const OPPOSITE: Record<Side, Side> = { top: 'bottom', bottom: 'top', left: 'right', right: 'left' }
const MAX_W = 360
const MAX_H = 280

/** One value that sets every side at once; empty while the sides differ. */
export function AllSides({ value, onChange }: { value: Margins; onChange: (v: number) => void }) {
  const common = commonValue(value)
  const [text, setText] = useState(common === null ? '' : String(+common.toFixed(2)))
  useEffect(() => { setText(common === null ? '' : String(+common.toFixed(2))) }, [common])
  return (
    <div className="relative w-24">
      <input
        type="text" inputMode="decimal" value={text} placeholder="mixed"
        onChange={(e) => {
          setText(e.target.value)
          const n = Number(e.target.value.replace(',', '.'))
          if (e.target.value.trim() !== '' && Number.isFinite(n)) onChange(Math.max(0, n))
        }}
        className="w-full rounded-md border border-slate-300 bg-white px-2 py-1.5 pr-8 text-right text-sm tabular-nums focus:border-indigo-500 focus:outline-none focus:ring-1 focus:ring-indigo-500"
      />
      <span className="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 text-xs text-slate-400">mm</span>
    </div>
  )
}

/**
 * Edits a label's white space: type the values, drag the guides over the preview, or detect it
 * from the artwork. `cell*` is the label size in the layout, `art*` the PDF's own size (the
 * artwork is centred in the cell, so they differ when the label size is overridden).
 */
export default function WhitespaceEditor({ path, view, artW, artH, cellW, cellH, value, onChange }: {
  path: string; view?: LabelView; artW: number; artH: number; cellW: number; cellH: number; value: Margins; onChange: (m: Margins) => void
}) {
  const [src, setSrc] = useState<string | null>(null)
  const [msg, setMsg] = useState<string | null>(null)
  const [side, setSide] = useState<Side | null>(null)
  const box = useRef<HTMLDivElement>(null)
  const s = Math.min(MAX_W / cellW, MAX_H / cellH)

  useEffect(() => {
    let alive = true
    setSrc(null)
    thumbnail(path, 900, view).then((u) => alive && setSrc(u)).catch(() => {})
    return () => { alive = false }
  }, [path, JSON.stringify(view)]) // eslint-disable-line react-hooks/exhaustive-deps

  const set = (side: Side, v: number) => onChange(clampWhitespace({ ...value, [side]: v }, cellW, cellH))

  const drag = (e: React.PointerEvent) => {
    if (!side || !box.current) return
    const r = box.current.getBoundingClientRect()
    const mm = side === 'left' ? (e.clientX - r.left) / s : side === 'right' ? (r.right - e.clientX) / s
      : side === 'top' ? (e.clientY - r.top) / s : (r.bottom - e.clientY) / s
    const size = side === 'left' || side === 'right' ? cellW : cellH
    const v = Math.min(Math.max(Math.round(mm * 10) / 10, 0), Math.max(size - value[OPPOSITE[side]], 0))
    if (v !== value[side]) onChange({ ...value, [side]: v })
  }

  const detect = async () => {
    setMsg('Looking at the artwork…')
    try {
      const url = await thumbnail(path, 1000, view)
      const m = await detectWhitespace(url, artW, artH, cellW, cellH)
      if (!m) { setMsg('Could not tell where the artwork ends (blank page, or a size the preview cannot match). Enter it by hand.'); return }
      onChange(m)
      setMsg(hasWhitespace(m) ? 'Detected from the artwork, rounded down to be safe. Adjust if needed.' : 'The artwork reaches the label edge on every side.')
    } catch { setMsg('Could not read the artwork.') }
  }

  const frame = { width: cellW * s, height: cellH * s }
  const shade = 'absolute bg-indigo-500/20 pointer-events-none'
  const guide = (sd: Side) => {
    const horizontal = sd === 'top' || sd === 'bottom'
    const pos = value[sd] * s
    const style: React.CSSProperties = horizontal
      ? { left: -6, right: -6, height: 12, [sd]: pos - 6, cursor: 'ns-resize' }
      : { top: -6, bottom: -6, width: 12, [sd]: pos - 6, cursor: 'ew-resize' }
    return (
      <div
        key={sd} style={style} className="absolute z-10 touch-none"
        onPointerDown={(e) => { e.stopPropagation(); setSide(sd); e.currentTarget.setPointerCapture(e.pointerId) }}
        onPointerMove={drag}
        onPointerUp={() => setSide(null)}
        title={`Drag to set the ${sd} white space`}
      >
        <div className={`absolute bg-indigo-600 ${horizontal ? 'left-1.5 right-1.5 top-1/2 h-px' : 'bottom-1.5 left-1/2 top-1.5 w-px'}`} />
        <div className={`absolute rounded-full border border-white bg-indigo-600 shadow ${horizontal ? 'left-1/2 top-1/2 h-3 w-5 -translate-x-1/2 -translate-y-1/2' : 'left-1/2 top-1/2 h-5 w-3 -translate-x-1/2 -translate-y-1/2'}`} />
      </div>
    )
  }

  return (
    <div className="space-y-3">
      <div className="flex justify-center rounded-lg bg-slate-100 p-4">
        <div ref={box} className="relative" style={frame}>
          <div className="absolute inset-0 overflow-hidden border border-slate-400 bg-white shadow-sm">
            {src
              ? <img src={src} alt="" draggable={false} className="absolute max-w-none"
                  style={{ left: ((cellW - artW) / 2) * s, top: ((cellH - artH) / 2) * s, width: artW * s, height: artH * s }} />
              : <div className="flex h-full items-center justify-center text-xs text-slate-400">…</div>}
            <div className={shade} style={{ left: 0, top: 0, right: 0, height: value.top * s }} />
            <div className={shade} style={{ left: 0, bottom: 0, right: 0, height: value.bottom * s }} />
            <div className={shade} style={{ left: 0, top: value.top * s, bottom: value.bottom * s, width: value.left * s }} />
            <div className={shade} style={{ right: 0, top: value.top * s, bottom: value.bottom * s, width: value.right * s }} />
          </div>
          {(['top', 'right', 'bottom', 'left'] as Side[]).map(guide)}
        </div>
      </div>

      <div className="grid grid-cols-3 items-center gap-2 text-xs text-slate-500">
        <span />
        <label className="space-y-0.5"><span>Top</span><NumField value={value.top} min={0} max={cellH} unit="mm" onChange={(n) => set('top', n)} /></label>
        <span />
        <label className="space-y-0.5"><span>Left</span><NumField value={value.left} min={0} max={cellW} unit="mm" onChange={(n) => set('left', n)} /></label>
        <span />
        <label className="space-y-0.5"><span>Right</span><NumField value={value.right} min={0} max={cellW} unit="mm" onChange={(n) => set('right', n)} /></label>
        <span />
        <label className="space-y-0.5"><span>Bottom</span><NumField value={value.bottom} min={0} max={cellH} unit="mm" onChange={(n) => set('bottom', n)} /></label>
        <span />
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <span className="text-sm text-slate-600">All sides</span>
        <AllSides value={value} onChange={(v) => onChange(clampWhitespace({ top: v, right: v, bottom: v, left: v }, cellW, cellH))} />
        <Button onClick={() => void detect()} title="Measure the blank border from the PDF's artwork">Detect from artwork</Button>
        <Button variant="ghost" onClick={() => { setMsg(null); onChange(noMargins) }} disabled={!hasWhitespace(value)}>Clear</Button>
      </div>
      {msg && <p className="text-xs text-slate-500">{msg}</p>}
      <p className="text-xs text-slate-500">
        Blank space inside the label's edge. For labels on the outer edge of a sheet, this much of the label may overlap the
        paper margin, since nothing prints there. It never reaches past the paper edge, the bleed or cut marks.
      </p>
    </div>
  )
}

/** Modal around the editor for a label in the current job. */
export function Modal({ title, onClose, children, wide }: { title: string; onClose: () => void; children: React.ReactNode; wide?: boolean }) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose() }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onClose])
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-4" onMouseDown={onClose}>
      <div className={`max-h-full w-full overflow-y-auto rounded-2xl bg-white p-6 shadow-2xl ${wide ? 'max-w-3xl' : 'max-w-lg'}`} onMouseDown={(e) => e.stopPropagation()}>
        <div className="mb-4 flex items-start justify-between gap-4">
          <h2 className="text-lg font-semibold">{title}</h2>
          <button onClick={onClose} className="text-slate-400 hover:text-slate-700" title="Close">✕</button>
        </div>
        {children}
      </div>
    </div>
  )
}

/** Edits a copy of the white space; nothing is stored until Apply, and Cancel (or Esc) discards it. */
export function WhitespaceDialog({ title, path, view, artW, artH, cellW, cellH, initial, onSave, onCancel }: {
  title: string; path: string; view?: LabelView; artW: number; artH: number; cellW: number; cellH: number
  initial: Margins; onSave: (m: Margins) => void; onCancel: () => void
}) {
  const [draft, setDraft] = useState<Margins>(initial)
  return (
    <Modal title={title} onClose={onCancel}>
      <WhitespaceEditor path={path} view={view} artW={artW} artH={artH} cellW={cellW} cellH={cellH} value={draft} onChange={setDraft} />
      <div className="mt-4 flex justify-end gap-2">
        <Button onClick={onCancel}>Cancel</Button>
        <Button variant="primary" onClick={() => onSave(draft)}>Apply</Button>
      </div>
    </Modal>
  )
}
