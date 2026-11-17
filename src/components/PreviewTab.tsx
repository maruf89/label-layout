import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { thumbnail } from '../lib/thumbs'
import { colorFor, effH, effW, fmt, isStale, useStore } from '../store'
import { Button } from './ui'

const PX = 4 // base pixels per millimetre (before zoom)

function Stat({ label, value, sub }: { label: string; value: string; sub?: string }) {
  return (
    <div className="rounded-lg bg-slate-50 px-3 py-2">
      <div className="text-[11px] uppercase tracking-wide text-slate-500">{label}</div>
      <div className="text-lg font-semibold tabular-nums text-slate-900">{value}</div>
      {sub && <div className="text-xs text-slate-500">{sub}</div>}
    </div>
  )
}

function Canvas() {
  const { layout, labels, settings, page, setPage } = useStore()
  const stale = useStore(isStale)
  const [thumbs, setThumbs] = useState<Record<number, string>>({})
  const [showUsable, setShowUsable] = useState(true)
  const [view, setView] = useState({ k: 1, x: 0, y: 0 })
  const viewRef = useRef(view)
  viewRef.current = view
  const box = useRef<HTMLDivElement>(null)
  const autoFit = useRef(true)
  const drag = useRef<{ sx: number; sy: number; vx: number; vy: number } | null>(null)

  const W = settings.sheet.width
  const H = settings.sheet.height
  const lay = layout!
  const usable = (() => {
    const s = settings.sheet
    const e = (m: number, p: number) => (s.respectPrinterArea ? Math.max(m, p) : m)
    const l = e(s.margins.left, s.printerMargins.left), r = e(s.margins.right, s.printerMargins.right)
    const t = e(s.margins.top, s.printerMargins.top), b = e(s.margins.bottom, s.printerMargins.bottom)
    return { x: l, y: t, w: W - l - r, h: H - t - b }
  })()

  // Thumbnails for the labels used in this layout.
  const usedKey = [...new Set(lay.placements.map((p) => p.labelId))].join(',')
  useEffect(() => {
    let alive = true
    for (const l of labels) {
      if (!lay.placements.some((p) => p.labelId === l.id)) continue
      thumbnail(l.path).then((u) => alive && setThumbs((t) => (t[l.id] === u ? t : { ...t, [l.id]: u }))).catch(() => {})
    }
    return () => { alive = false }
  }, [usedKey, labels]) // eslint-disable-line react-hooks/exhaustive-deps

  const fit = useCallback(() => {
    const el = box.current
    if (!el) return
    const k = Math.min((el.clientWidth - 48) / (W * PX), (el.clientHeight - 48) / (H * PX))
    autoFit.current = true
    setView({ k, x: (el.clientWidth - W * PX * k) / 2, y: (el.clientHeight - H * PX * k) / 2 })
  }, [W, H])

  useLayoutEffect(() => { fit() }, [fit])
  useEffect(() => {
    const el = box.current
    if (!el) return
    const ro = new ResizeObserver(() => { if (autoFit.current) fit() })
    ro.observe(el)
    return () => ro.disconnect()
  }, [fit])

  const zoomAt = useCallback((mx: number, my: number, factor: number) => {
    const v = viewRef.current
    const nk = Math.min(40, Math.max(0.05, v.k * factor))
    const f = nk / v.k
    autoFit.current = false
    setView({ k: nk, x: mx - (mx - v.x) * f, y: my - (my - v.y) * f })
  }, [])

  useEffect(() => {
    const el = box.current
    if (!el) return
    const onWheel = (e: WheelEvent) => {
      e.preventDefault()
      const r = el.getBoundingClientRect()
      zoomAt(e.clientX - r.left, e.clientY - r.top, Math.exp(-e.deltaY * 0.0015))
    }
    el.addEventListener('wheel', onWheel, { passive: false })
    return () => el.removeEventListener('wheel', onWheel)
  }, [zoomAt])

  const zoomCentre = (f: number) => { const el = box.current; if (el) zoomAt(el.clientWidth / 2, el.clientHeight / 2, f) }
  const actualSize = () => {
    const el = box.current
    if (!el) return
    const k = (96 / 25.4) / PX
    autoFit.current = false
    setView({ k, x: (el.clientWidth - W * PX * k) / 2, y: Math.max(16, (el.clientHeight - H * PX * k) / 2) })
  }

  const pg = Math.min(page, Math.max(0, lay.pages - 1))
  const placements = lay.placements.filter((p) => p.page === pg)
  const ps = lay.stats.perPage[pg]
  const byId = new Map(labels.map((l) => [l.id, l]))

  return (
    <div className="flex h-full min-h-0">
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="flex items-center gap-2 border-b border-slate-200 bg-white px-4 py-2">
          <Button onClick={() => setPage(Math.max(0, pg - 1))} disabled={pg === 0}>‹</Button>
          <span className="min-w-[88px] text-center text-sm tabular-nums">Sheet <b>{pg + 1}</b> of {lay.pages}</span>
          <Button onClick={() => setPage(Math.min(lay.pages - 1, pg + 1))} disabled={pg >= lay.pages - 1}>›</Button>
          <div className="mx-2 h-5 w-px bg-slate-200" />
          <Button variant="ghost" onClick={() => zoomCentre(1 / 1.25)}>−</Button>
          <span className="w-12 text-center text-xs tabular-nums text-slate-500">{Math.round(view.k * PX / (96 / 25.4) * 100)}%</span>
          <Button variant="ghost" onClick={() => zoomCentre(1.25)}>＋</Button>
          <Button variant="ghost" onClick={fit}>Fit</Button>
          <Button variant="ghost" onClick={actualSize}>Actual size</Button>
          <label className="ml-auto flex items-center gap-2 text-xs text-slate-600">
            <input type="checkbox" checked={showUsable} onChange={(e) => setShowUsable(e.target.checked)} className="accent-indigo-600" />
            show printable area
          </label>
        </div>
        {stale && (
          <div className="border-b border-amber-200 bg-amber-50 px-4 py-2 text-sm text-amber-800">
            Labels or settings changed since this layout was calculated. Click <b>Optimize</b> to update it; export is disabled until then.
          </div>
        )}
        <div
          ref={box}
          className="relative flex-1 cursor-grab overflow-hidden bg-slate-200 active:cursor-grabbing"
          onPointerDown={(e) => { drag.current = { sx: e.clientX, sy: e.clientY, vx: view.x, vy: view.y }; e.currentTarget.setPointerCapture(e.pointerId) }}
          onPointerMove={(e) => {
            const d = drag.current
            if (!d) return
            autoFit.current = false
            setView((v) => ({ ...v, x: d.vx + e.clientX - d.sx, y: d.vy + e.clientY - d.sy }))
          }}
          onPointerUp={() => { drag.current = null }}
        >
          <div style={{ position: 'absolute', left: 0, top: 0, width: W * PX, height: H * PX, transform: `translate(${view.x}px, ${view.y}px) scale(${view.k})`, transformOrigin: '0 0' }}>
            <svg viewBox={`0 0 ${W} ${H}`} width="100%" height="100%" style={{ display: 'block', filter: 'drop-shadow(0 2px 8px rgba(15,23,42,.25))' }}>
              <defs>
                {labels.map((l) => <clipPath key={l.id} id={`clip-${l.id}`}><rect x={0} y={0} width={effW(l)} height={effH(l)} /></clipPath>)}
              </defs>
              <rect x={0} y={0} width={W} height={H} fill="#fff" />
              {showUsable && <rect x={usable.x} y={usable.y} width={usable.w} height={usable.h} fill="none" stroke="#94a3b8" strokeWidth={0.25} strokeDasharray="2 2" />}
              {placements.map((p) => {
                const l = byId.get(p.labelId)
                if (!l) return null
                const cw = effW(l), ch = effH(l)
                // Same transform as the PDF exporter: 90° clockwise around the cell.
                const tf = p.rotated ? `translate(${p.x + p.w} ${p.y}) rotate(90)` : `translate(${p.x} ${p.y})`
                const c = colorFor(l.id)
                return (
                  <g key={`${p.labelId}-${p.copy}`}>
                    <title>{`${l.name} #${p.copy + 1}${p.rotated ? ' · rotated 90°' : ''}${p.required ? '' : ' · optional extra'}`}</title>
                    <rect x={p.x} y={p.y} width={p.w} height={p.h} fill={c} fillOpacity={0.12} />
                    {thumbs[l.id] && (
                      <g transform={tf} clipPath={`url(#clip-${l.id})`}>
                        <image href={thumbs[l.id]} x={(cw - l.detectedW) / 2} y={(ch - l.detectedH) / 2} width={l.detectedW} height={l.detectedH} preserveAspectRatio="none" />
                      </g>
                    )}
                    <rect x={p.x} y={p.y} width={p.w} height={p.h} fill="none" stroke={c} strokeWidth={0.35} strokeDasharray={p.required ? undefined : '1.6 1'} />
                  </g>
                )
              })}
            </svg>
          </div>
        </div>
      </div>

      <aside className="w-[320px] shrink-0 space-y-4 overflow-y-auto border-l border-slate-200 bg-white p-4">
        <div className="grid grid-cols-2 gap-2">
          <Stat label="Sheets" value={String(lay.pages)} />
          <Stat label="Placed" value={`${lay.stats.placedRequired} / ${lay.stats.totalRequired}`} sub="required labels" />
          <Stat label="Extra fillers" value={String(lay.stats.placedExtra)} sub="optional, placed" />
          <Stat label="Rotated" value={String(lay.stats.rotatedCount)} sub="of all placed" />
          <Stat label="Utilisation" value={`${lay.stats.overallUtilization.toFixed(1)}%`} sub="of printable area, all sheets" />
          <Stat label="This sheet" value={`${ps ? ps.utilization.toFixed(1) : '0'}%`} sub={ps ? `${(ps.remainingArea / 100).toFixed(1)} cm² unused` : ''} />
        </div>

        {lay.warnings.length > 0 && (
          <div className="rounded-lg border border-amber-200 bg-amber-50 p-3 text-xs text-amber-800">
            {lay.warnings.map((w, i) => <div key={i}>⚠ {w}</div>)}
            {lay.unplaced.length > 0 && <div className="mt-1 font-medium">{lay.unplaced.length} label(s) could not be placed.</div>}
          </div>
        )}

        <div>
          <h4 className="mb-2 text-xs font-semibold uppercase tracking-wide text-slate-500">On sheet {pg + 1}</h4>
          <table className="w-full text-sm">
            <tbody>
              {ps?.counts.map((c) => {
                const l = byId.get(c.labelId)
                return (
                  <tr key={c.labelId} className="border-t border-slate-100">
                    <td className="py-1.5 pr-2"><span className="inline-block h-2.5 w-2.5 rounded-sm" style={{ background: colorFor(c.labelId) }} /></td>
                    <td className="max-w-[130px] truncate py-1.5 pr-2" title={l?.name}>{l?.name ?? `#${c.labelId}`}<div className="text-xs text-slate-400">{l ? `${fmt(effW(l))} × ${fmt(effH(l))} mm` : ''}</div></td>
                    <td className="py-1.5 text-right tabular-nums">
                      {c.required}{c.extra > 0 && <span className="text-amber-600"> +{c.extra}</span>}
                      {c.rotated > 0 && <div className="text-xs text-slate-400">{c.rotated} rotated</div>}
                    </td>
                  </tr>
                )
              })}
            </tbody>
          </table>
        </div>

        <details className="text-sm">
          <summary className="cursor-pointer text-xs font-semibold uppercase tracking-wide text-slate-500">Strategy comparison</summary>
          <div className="mt-2 text-xs text-slate-600">Chosen: <b>{lay.strategy}</b></div>
          <ul className="mt-2 space-y-1 text-xs">
            {lay.candidates.map((c) => (
              <li key={c.name} className={`flex justify-between gap-2 rounded px-2 py-1 ${c.chosen ? 'bg-indigo-50 text-indigo-900' : 'text-slate-600'}`}>
                <span className="truncate">{c.name}</span>
                <span className="shrink-0 tabular-nums">{c.pages} sheet{c.pages === 1 ? '' : 's'}{c.guillotine ? ' · ✂' : ''}</span>
              </li>
            ))}
          </ul>
          <div className="mt-1 text-[11px] text-slate-400">✂ = can be cut with straight edge-to-edge cuts</div>
        </details>
      </aside>
    </div>
  )
}

export default function PreviewTab() {
  const layout = useStore((s) => s.layout)
  const setTab = useStore((s) => s.setTab)
  if (!layout) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-3 text-slate-500">
        <div className="text-4xl">📄</div>
        <div>No layout yet. Add labels, then click <b>Optimize</b>.</div>
        <Button onClick={() => setTab('labels')}>Go to Labels</Button>
      </div>
    )
  }
  if (layout.pages === 0) {
    return <div className="flex h-full items-center justify-center text-slate-500">Nothing could be placed. {layout.warnings.join(' ')}</div>
  }
  return <Canvas />
}
