import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { api } from '../lib/api'
import { thumbnail } from '../lib/thumbs'
import type { Mark, Placement, Violation } from '../lib/types'
import { describeWhitespace, hasWhitespace, noMargins, outlineSegments, overhangFor, printableArea, rotateCw } from '../lib/whitespace'
import { colorFor, effH, effW, fmt, isStale, labelView, pKey, toInput, useStore } from '../store'
import { Button } from './ui'

const PX = 4 // base pixels per millimetre (before zoom)
const MOD = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘' : 'Ctrl+'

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
  const { layout, labels, settings, page, setPage, pinned, editPlacements, togglePin, reoptimizeRest, busy, undo, redo } = useStore()
  const canUndo = useStore((s) => s.past.length > 0)
  const canRedo = useStore((s) => s.future.length > 0)
  const stale = useStore(isStale)
  const [thumbs, setThumbs] = useState<Record<number, string>>({})
  const [showUsable, setShowUsable] = useState(true)
  const [view, setView] = useState({ k: 1, x: 0, y: 0 })
  const viewRef = useRef(view)
  viewRef.current = view
  const box = useRef<HTMLDivElement>(null)
  const autoFit = useRef(true)
  const drag = useRef<{ sx: number; sy: number; vx: number; vy: number } | null>(null)
  // Manual repositioning: `ldrag` is the gesture, `draft` the placement being dragged.
  const ldrag = useRef<{ key: string; dx: number; dy: number; moved: boolean; axis: 'x' | 'y' | null } | null>(null)
  const lastPtr = useRef({ x: 0, y: 0 })
  // While Shift locks a drag to one direction, the guide line shown through the label.
  const [axisLock, setAxisLock] = useState<'x' | 'y' | null>(null)
  const [selected, setSelected] = useState<string | null>(null)
  const [draft, setDraft] = useState<Placement | null>(null)
  const [issues, setIssues] = useState<Violation[]>([])
  const [draftMarks, setDraftMarks] = useState<Mark[] | null>(null)
  // Marks for the current settings: the layout's own were made with the settings of its Optimize.
  const [liveMarks, setLiveMarks] = useState<Mark[] | null>(null)
  const seq = useRef(0)

  const W = settings.sheet.width
  const H = settings.sheet.height
  const lay = layout!
  // The engine reports the area it actually used (margins grown for bleed and crop marks).
  const usable = lay.usable

  // Thumbnails for the labels used in this layout.
  const usedKey = [...new Set(lay.placements.map((p) => p.labelId))].join(',')
  useEffect(() => {
    let alive = true
    for (const l of labels) {
      if (!lay.placements.some((p) => p.labelId === l.id)) continue
      thumbnail(l.path, 720, labelView(l)).then((u) => alive && setThumbs((t) => (t[l.id] === u ? t : { ...t, [l.id]: u }))).catch(() => {})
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
  const placements = lay.placements.filter((p) => p.page === pg).map((p) => (draft && pKey(p) === pKey(draft) ? draft : p))
  const marks = (draftMarks ?? liveMarks ?? lay.marks).filter((m) => m.page === pg)
  const hide = settings.cut.hideInMargins
  const printable = printableArea(settings)
  const clip = hide ? 'url(#printable)' : undefined
  const bleed = settings.bleed
  const ps = lay.stats.perPage[pg]
  const byId = new Map(labels.map((l) => [l.id, l]))


  const inputs = useCallback(() => labels.map(toInput), [labels])
  const settingsSig = JSON.stringify(settings)
  useEffect(() => {
    let alive = true
    api.checkLayout(inputs(), settings, lay.placements).then((a) => { if (alive) setLiveMarks(a.marks) }).catch(() => {})
    return () => { alive = false }
  }, [settingsSig, lay.placements, inputs]) // eslint-disable-line react-hooks/exhaustive-deps
  const toMm = (cx: number, cy: number) => {
    const r = box.current!.getBoundingClientRect()
    const k = PX * viewRef.current.k
    return { x: (cx - r.left - viewRef.current.x) / k, y: (cy - r.top - viewRef.current.y) / k }
  }

  /** Snap a top-left position to the sheet's usable edges and to neighbouring labels. */
  const snap = (p: Placement, x: number, y: number) => {
    const th = 8 / (PX * viewRef.current.k) // 8 screen pixels
    const others = lay.placements.filter((o) => o.page === p.page && pKey(o) !== pKey(p))
    // A label with white space may sit partly in the margin: offer both that edge and the plain one.
    const ext = overhangFor(byId.get(p.labelId)?.whitespace ?? noMargins, p.rotated, lay.overhangLimit)
    const xs = [usable.x, usable.x - ext.left, usable.x + usable.w - p.w, usable.x + usable.w + ext.right - p.w]
    const ys = [usable.y, usable.y - ext.top, usable.y + usable.h - p.h, usable.y + usable.h + ext.bottom - p.h]
    for (const o of others) {
      xs.push(o.x + o.w + lay.gapX, o.x - p.w - lay.gapX, o.x, o.x + o.w - p.w)
      ys.push(o.y + o.h + lay.gapY, o.y - p.h - lay.gapY, o.y, o.y + o.h - p.h)
    }
    const near = (v: number, c: number[]) => c.reduce((b, t) => (Math.abs(t - v) < Math.abs(b - v) ? t : b), v)
    const sx = near(x, xs), sy = near(y, ys)
    return { x: Math.abs(sx - x) <= th ? sx : x, y: Math.abs(sy - y) <= th ? sy : y }
  }

  // One check at a time while dragging: the newest request waits and runs when the current one ends.
  const checking = useRef(false)
  const waiting = useRef<Placement[] | null>(null)
  const check = async (next: Placement[]) => {
    if (checking.current) { waiting.current = next; return }
    checking.current = true
    const my = ++seq.current
    try {
      const a = await api.checkLayout(inputs(), settings, next)
      if (my === seq.current) { setIssues(a.violations); setDraftMarks(a.marks) }
    } catch { /* ignore transient errors while dragging */ }
    checking.current = false
    const again = waiting.current
    waiting.current = null
    if (again) void check(again)
  }

  const startLabelDrag = (e: React.PointerEvent, p: Placement) => {
    e.stopPropagation()
    if (stale) { setSelected(pKey(p)); return } // the layout no longer matches the inputs
    const m = toMm(e.clientX, e.clientY)
    ldrag.current = { key: pKey(p), dx: m.x - p.x, dy: m.y - p.y, moved: false, axis: null }
    setSelected(pKey(p))
    box.current?.setPointerCapture(e.pointerId)
  }

  const moveLabelDrag = (cx: number, cy: number, shift: boolean) => {
    const g = ldrag.current
    if (!g) return
    const orig = lay.placements.find((p) => pKey(p) === g.key)
    if (!orig) return
    const m = toMm(cx, cy)
    let nx = m.x - g.dx, ny = m.y - g.dy
    if (Math.hypot(nx - orig.x, ny - orig.y) <= 0.3 && !g.moved) return
    g.moved = true
    // Holding Shift locks the move to the direction the pointer has travelled furthest.
    let undecided = false
    if (shift) {
      if (!g.axis) {
        const ax = Math.abs(nx - orig.x), ay = Math.abs(ny - orig.y)
        if (Math.max(ax, ay) < 6 / (PX * viewRef.current.k)) undecided = true // under 6 screen px: stay put
        else g.axis = ax >= ay ? 'x' : 'y'
      }
    } else {
      g.axis = null
    }
    setAxisLock(g.axis)
    let pos = { x: orig.x, y: orig.y }
    if (!undecided) {
      pos = snap(orig, nx, ny)
      if (g.axis === 'x') pos.y = orig.y
      if (g.axis === 'y') pos.x = orig.x
    }
    const d = { ...orig, x: pos.x, y: pos.y }
    setDraft(d)
    void check(lay.placements.map((p) => (pKey(p) === g.key ? d : p)))
  }

  const endLabelDrag = async () => {
    const g = ldrag.current
    ldrag.current = null
    setAxisLock(null)
    if (!g || !g.moved || !draft) { setDraft(null); return }
    const d = draft
    const ok = await editPlacements(lay.placements.map((p) => (pKey(p) === g.key ? d : p)), [g.key])
    seq.current++
    setDraft(null); setIssues([]); setDraftMarks(null)
    void ok
  }

  const edit = async (key: string, f: (p: Placement) => Placement, coalesce?: string) => {
    const cur = lay.placements.find((p) => pKey(p) === key)
    if (!cur) return
    await editPlacements(lay.placements.map((p) => (pKey(p) === key ? f(p) : p)), [key], coalesce)
  }
  const rotateSel = () => selected && void edit(selected, (p) => ({ ...p, rotated: !p.rotated, w: p.h, h: p.w }))

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!selected || (e.target instanceof HTMLElement && /INPUT|SELECT|TEXTAREA/.test(e.target.tagName))) return
      const step = e.shiftKey ? 1 : 0.1
      const d: Record<string, [number, number]> = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }
      if (d[e.key]) { e.preventDefault(); void edit(selected, (p) => ({ ...p, x: +(p.x + d[e.key][0]).toFixed(4), y: +(p.y + d[e.key][1]).toFixed(4) }), `nudge:${selected}`) }
      else if (e.key === 'r' || e.key === 'R') { e.preventDefault(); rotateSel() }
      else if (e.key === 'Escape') setSelected(null)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  })

  // Undo / redo (Cmd or Ctrl + Z, plus Shift to redo), and Shift pressed or released mid-drag.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Shift' && ldrag.current) { moveLabelDrag(lastPtr.current.x, lastPtr.current.y, e.type === 'keydown'); return }
      if (e.type !== 'keydown' || !(e.metaKey || e.ctrlKey)) return
      if (e.target instanceof HTMLElement && /INPUT|SELECT|TEXTAREA/.test(e.target.tagName)) return
      const k = e.key.toLowerCase()
      if (ldrag.current || stale) return
      if (k === 'z' && !e.shiftKey) { e.preventDefault(); undo() }
      else if ((k === 'z' && e.shiftKey) || k === 'y') { e.preventDefault(); redo() }
    }
    window.addEventListener('keydown', onKey)
    window.addEventListener('keyup', onKey)
    return () => { window.removeEventListener('keydown', onKey); window.removeEventListener('keyup', onKey) }
  })

  const sel = selected ? lay.placements.find((p) => pKey(p) === selected) ?? null : null
  const selLabel = sel ? byId.get(sel.labelId) : undefined
  const pinnedHere = pinned.filter((k) => lay.placements.some((p) => pKey(p) === k)).length
  const draftBad = issues.length > 0

  return (
    <div className="flex h-full min-h-0">
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="flex items-center gap-2 border-b border-slate-200 bg-white px-4 py-2">
          <Button onClick={() => setPage(Math.max(0, pg - 1))} disabled={pg === 0}>‹</Button>
          <span className="min-w-[88px] text-center text-sm tabular-nums">Sheet <b>{pg + 1}</b> of {lay.pages}</span>
          <Button onClick={() => setPage(Math.min(lay.pages - 1, pg + 1))} disabled={pg >= lay.pages - 1}>›</Button>
          <div className="mx-2 h-5 w-px bg-slate-200" />
          <Button variant="ghost" onClick={undo} disabled={!canUndo || stale} title={`Undo the last change (${MOD}Z)`}>↶ Undo</Button>
          <Button variant="ghost" onClick={redo} disabled={!canRedo || stale} title={`Redo (${MOD}⇧Z)`}>↷ Redo</Button>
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
          onPointerDown={(e) => { setSelected(null); drag.current = { sx: e.clientX, sy: e.clientY, vx: view.x, vy: view.y }; e.currentTarget.setPointerCapture(e.pointerId) }}
          onPointerMove={(e) => {
            lastPtr.current = { x: e.clientX, y: e.clientY }
            if (ldrag.current) { moveLabelDrag(e.clientX, e.clientY, e.shiftKey); return }
            const d = drag.current
            if (!d) return
            autoFit.current = false
            setView((v) => ({ ...v, x: d.vx + e.clientX - d.sx, y: d.vy + e.clientY - d.sy }))
          }}
          onPointerUp={() => { drag.current = null; if (ldrag.current) void endLabelDrag() }}
        >
          <div style={{ position: 'absolute', left: 0, top: 0, width: W * PX, height: H * PX, transform: `translate(${view.x}px, ${view.y}px) scale(${view.k})`, transformOrigin: '0 0' }}>
            <svg viewBox={`0 0 ${W} ${H}`} width="100%" height="100%" style={{ display: 'block', filter: 'drop-shadow(0 2px 8px rgba(15,23,42,.25))' }}>
              <defs>
                {labels.map((l) => <clipPath key={l.id} id={`clip-${l.id}`}><rect x={0} y={0} width={effW(l)} height={effH(l)} /></clipPath>)}
                <clipPath id="printable"><rect x={printable.x} y={printable.y} width={printable.w} height={printable.h} /></clipPath>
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
                const key = pKey(p)
                const isDraft = draft && pKey(draft) === key
                const bad = isDraft && draftBad
                return (
                  <g key={key} style={{ cursor: 'move' }} onPointerDown={(e) => startLabelDrag(e, p)}>
                    <title>{`${l.name} #${p.copy + 1}${p.rotated ? ' · rotated 90°' : ''}${p.required ? '' : ' · optional extra'}${pinned.includes(key) ? ' · fixed' : ''}`}</title>
                    {bleed > 0 && <rect x={p.x - bleed} y={p.y - bleed} width={p.w + 2 * bleed} height={p.h + 2 * bleed} fill="none" stroke="#ec4899" strokeWidth={0.15} strokeDasharray="0.8 0.8" opacity={0.7} />}
                    <rect x={p.x} y={p.y} width={p.w} height={p.h} fill={bad ? '#ef4444' : c} fillOpacity={bad ? 0.35 : 0.12} />
                    {thumbs[l.id] && (
                      <g clipPath={clip}>
                        <g transform={tf} clipPath={`url(#clip-${l.id})`} opacity={bad ? 0.6 : 1}>
                          <image href={thumbs[l.id]} x={(cw - l.detectedW) / 2} y={(ch - l.detectedH) / 2} width={l.detectedW} height={l.detectedH} preserveAspectRatio="none" />
                        </g>
                      </g>
                    )}
                    {showUsable && hasWhitespace(l.whitespace) && (() => {
                      const ws = p.rotated ? rotateCw(l.whitespace) : l.whitespace
                      return <rect x={p.x + ws.left} y={p.y + ws.top} width={Math.max(0, p.w - ws.left - ws.right)} height={Math.max(0, p.h - ws.top - ws.bottom)}
                        fill="none" stroke={c} strokeWidth={0.15} strokeDasharray="0.6 0.6" opacity={0.7} pointerEvents="none" />
                    })()}
                    <rect x={p.x} y={p.y} width={p.w} height={p.h} fill="none" stroke={bad ? '#dc2626' : selected === key ? '#4f46e5' : c} clipPath={selected === key || bad ? undefined : clip}
                      strokeWidth={selected === key || bad ? 0.7 : 0.35} strokeDasharray={p.required ? undefined : '1.6 1'} />
                    {pinned.includes(key) && <circle cx={p.x + 2} cy={p.y + 2} r={1.1} fill="#4f46e5" stroke="#fff" strokeWidth={0.3} />}
                  </g>
                )
              })}
              {axisLock && draft && (
                <line stroke="#4f46e5" strokeWidth={0.25} strokeDasharray="1.5 1.5" pointerEvents="none"
                  {...(axisLock === 'x' ? { x1: 0, x2: W, y1: draft.y + draft.h / 2, y2: draft.y + draft.h / 2 } : { y1: 0, y2: H, x1: draft.x + draft.w / 2, x2: draft.x + draft.w / 2 })} />
              )}
              <g clipPath={clip}>
              {settings.cut.outline && outlineSegments(placements, settings).map((m, i) => (
                <line key={`o${i}`} x1={m.x1} y1={m.y1} x2={m.x2} y2={m.y2} stroke={settings.cut.color} strokeWidth={Math.max(settings.cut.thickness, 0.1)} pointerEvents="none" />
              ))}
              {marks.map((m, i) => (
                <line key={i} x1={m.x1} y1={m.y1} x2={m.x2} y2={m.y2} stroke={settings.cut.color} strokeWidth={Math.max(settings.cut.thickness, 0.1)} pointerEvents="none" />
              ))}
              </g>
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

        <div className="rounded-lg border border-slate-200 p-3 text-sm">
          <div className="text-xs font-semibold uppercase tracking-wide text-slate-500">Adjust by hand</div>
          {sel && selLabel ? (
            <div className="mt-2 space-y-2">
              <div className="truncate font-medium" title={selLabel.name}>{selLabel.name} <span className="text-slate-400">#{sel.copy + 1}</span></div>
              <div className="text-xs text-slate-500 tabular-nums">x {fmt(sel.x)} · y {fmt(sel.y)} mm · {fmt(sel.w)} × {fmt(sel.h)} mm{sel.rotated ? ' · rotated' : ''}</div>
              {hasWhitespace(selLabel.whitespace) && (
                <div className="text-xs text-slate-500">
                  White space {describeWhitespace(selLabel.whitespace)}
                  {(() => {
                    const r = [['left', usable.x - sel.x], ['top', usable.y - sel.y], ['right', sel.x + sel.w - usable.x - usable.w], ['bottom', sel.y + sel.h - usable.y - usable.h]]
                      .filter(([, v]) => (v as number) > 0.05).map(([n, v]) => `${n} ${fmt(v as number)}`)
                    return r.length ? ` · reaches into the margin: ${r.join(', ')} mm` : ''
                  })()}
                </div>
              )}
              <div className="flex flex-wrap gap-2">
                <Button onClick={rotateSel} disabled={!selLabel.canRotate || !settings.allowRotation} title="Rotate 90° (R)">Rotate</Button>
                <Button onClick={() => togglePin(pKey(sel))}>{pinned.includes(pKey(sel)) ? 'Unfix' : 'Fix in place'}</Button>
              </div>
            </div>
          ) : (
            <p className="mt-1 text-xs text-slate-500">Drag a label to move it; it snaps to edges and neighbours. Hold Shift while dragging to keep to one direction. Arrow keys nudge (Shift = 1 mm), R rotates, {MOD}Z undoes.</p>
          )}
          {draftBad && (
            <div className="mt-2 rounded bg-red-50 p-2 text-xs text-red-700">{issues[0].detail}{issues.length > 1 ? ` (+${issues.length - 1} more)` : ''}. It will snap back if you drop it here.</div>
          )}
          <div className="mt-3 border-t border-slate-100 pt-3">
            <Button className="w-full" onClick={() => void reoptimizeRest()} disabled={pinnedHere === 0 || busy === 'optimize' || stale}
              title="Keeps fixed labels where they are and packs everything else around them">
              Re-optimize the rest
            </Button>
            <p className="mt-1 text-xs text-slate-500">{pinnedHere === 0 ? 'Labels you move are fixed automatically.' : `${pinnedHere} label${pinnedHere === 1 ? '' : 's'} fixed (blue dot).`}</p>
          </div>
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
