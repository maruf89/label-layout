import { useEffect, useState } from 'react'
import { open } from '@tauri-apps/plugin-dialog'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { thumbnail } from '../lib/thumbs'
import { colorFor, effH, effW, fmt, useStore, type Label } from '../store'
import { Button, NumField } from './ui'

function Thumb({ path, color }: { path: string; color: string }) {
  const [src, setSrc] = useState<string | null>(null)
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    let alive = true
    setSrc(null); setFailed(false)
    thumbnail(path, 240).then((u) => alive && setSrc(u)).catch(() => alive && setFailed(true))
    return () => { alive = false }
  }, [path])
  return (
    <div className="flex h-14 w-20 items-center justify-center overflow-hidden rounded border bg-white" style={{ borderColor: color }}>
      {src ? <img src={src} alt="" className="max-h-full max-w-full object-contain" draggable={false} />
        : <span className="text-[10px] text-slate-400">{failed ? 'no preview' : '…'}</span>}
    </div>
  )
}

function Row({ l }: { l: Label }) {
  const { updateLabel, removeLabel, replacePath } = useStore()
  const overridden = l.overrideW !== null || l.overrideH !== null
  const replace = async () => {
    const f = await open({ multiple: false, filters: [{ name: 'PDF', extensions: ['pdf'] }] })
    if (typeof f === 'string') void replacePath(l.id, f)
  }
  return (
    <tr className="border-t border-slate-100 align-middle">
      <td className="py-2 pl-4 pr-3"><Thumb path={l.path} color={colorFor(l.id)} /></td>
      <td className="max-w-[260px] py-2 pr-3">
        <div className="truncate text-sm font-medium text-slate-900" title={l.path}>{l.name}</div>
        <div className="text-xs text-slate-500">
          detected {fmt(l.detectedW)} × {fmt(l.detectedH)} mm{l.boxSource !== 'MediaBox' ? ` · ${l.boxSource}` : ''}
        </div>
        {l.warnings.map((w, i) => <div key={i} className="mt-0.5 text-xs text-amber-600">⚠ {w}</div>)}
      </td>
      <td className="py-2 pr-3">
        <div className="flex items-center gap-1.5">
          <NumField className="w-[76px]" value={effW(l)} min={1} unit="mm" onChange={(n) => updateLabel(l.id, { overrideW: Math.abs(n - l.detectedW) < 0.005 ? null : n })} />
          <span className="text-slate-400">×</span>
          <NumField className="w-[76px]" value={effH(l)} min={1} unit="mm" onChange={(n) => updateLabel(l.id, { overrideH: Math.abs(n - l.detectedH) < 0.005 ? null : n })} />
          {overridden && <button className="text-xs text-indigo-600 hover:underline" title="Use the detected size" onClick={() => updateLabel(l.id, { overrideW: null, overrideH: null })}>reset</button>}
        </div>
        {overridden && <div className="mt-0.5 text-xs text-slate-500">artwork is centred and cropped, never scaled</div>}
      </td>
      <td className="py-2 pr-3"><NumField className="w-20" integer min={0} max={100000} value={l.quantity} onChange={(n) => updateLabel(l.id, { quantity: n })} /></td>
      <td className="py-2 pr-3">
        <select
          className="rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm"
          value={l.required ? 'req' : 'opt'}
          onChange={(e) => updateLabel(l.id, { required: e.target.value === 'req' })}
          title="Optional labels only fill leftover space and never add pages"
        >
          <option value="req">Required</option>
          <option value="opt">Optional filler</option>
        </select>
      </td>
      <td className="py-2 pr-3">
        <label className="inline-flex cursor-pointer items-center gap-2 text-sm text-slate-600">
          <input type="checkbox" checked={l.canRotate} onChange={(e) => updateLabel(l.id, { canRotate: e.target.checked })} className="h-4 w-4 accent-indigo-600" />
          {l.canRotate ? 'Can rotate' : 'Locked'}
        </label>
      </td>
      <td className="whitespace-nowrap py-2 pr-4 text-right">
        <Button variant="ghost" onClick={replace}>Replace</Button>
        <Button variant="danger" onClick={() => removeLabel(l.id)} title="Remove">✕</Button>
      </td>
    </tr>
  )
}

export default function LabelsTab() {
  const { labels, addPaths, busy } = useStore()
  const [dragging, setDragging] = useState(false)

  useEffect(() => {
    let un: (() => void) | undefined
    try {
      void getCurrentWebview().onDragDropEvent((e) => {
        const p = e.payload
        if (p.type === 'enter' || p.type === 'over') setDragging(true)
        else if (p.type === 'drop') { setDragging(false); void addPaths(p.paths) }
        else setDragging(false)
      }).then((u) => { un = u })
    } catch { /* not running inside Tauri */ }
    return () => un?.()
  }, [addPaths])

  const pick = async () => {
    const f = await open({ multiple: true, filters: [{ name: 'PDF labels', extensions: ['pdf'] }] })
    if (Array.isArray(f)) void addPaths(f)
    else if (typeof f === 'string') void addPaths([f])
  }

  const total = labels.reduce((n, l) => n + (l.required ? l.quantity : 0), 0)
  const extra = labels.reduce((n, l) => n + (l.required ? 0 : l.quantity), 0)

  return (
    <div className="relative mx-auto flex h-full max-w-6xl flex-col gap-4 p-6">
      {labels.length === 0 ? (
        <button
          onClick={pick}
          className={`flex flex-1 flex-col items-center justify-center rounded-2xl border-2 border-dashed text-center transition ${dragging ? 'border-indigo-500 bg-indigo-50' : 'border-slate-300 bg-white hover:border-slate-400'}`}
        >
          <div className="text-5xl">🏷️</div>
          <div className="mt-3 text-lg font-semibold text-slate-800">Drop your label PDFs here</div>
          <div className="mt-1 text-sm text-slate-500">or click to choose files · one PDF per label · sizes are read automatically</div>
          {busy === 'import' && <div className="mt-3 text-sm text-indigo-600">Reading PDFs…</div>}
        </button>
      ) : (
        <>
          <div className="flex items-center justify-between">
            <div className="text-sm text-slate-600">
              <b className="text-slate-900">{labels.length}</b> label type{labels.length === 1 ? '' : 's'} · <b className="text-slate-900">{total}</b> required
              {extra > 0 && <> · up to <b className="text-slate-900">{extra}</b> optional fillers</>}
            </div>
            <Button onClick={pick} disabled={busy === 'import'}>＋ Add PDFs</Button>
          </div>
          <div className={`flex-1 overflow-auto rounded-xl border bg-white shadow-sm transition ${dragging ? 'border-indigo-500 ring-2 ring-indigo-200' : 'border-slate-200'}`}>
            <table className="w-full text-left">
              <thead className="sticky top-0 bg-slate-50 text-xs uppercase tracking-wide text-slate-500">
                <tr>
                  <th className="py-2 pl-4 pr-3 font-medium"></th>
                  <th className="py-2 pr-3 font-medium">Label</th>
                  <th className="py-2 pr-3 font-medium">Size</th>
                  <th className="py-2 pr-3 font-medium">Quantity</th>
                  <th className="py-2 pr-3 font-medium">Use as</th>
                  <th className="py-2 pr-3 font-medium">Rotation</th>
                  <th></th>
                </tr>
              </thead>
              <tbody>{labels.map((l) => <Row key={l.id} l={l} />)}</tbody>
            </table>
          </div>
          <p className="text-xs text-slate-500">Drop more PDFs anywhere on this tab. Sizes come from each PDF's own page box (rotation and UserUnit included).</p>
        </>
      )}
    </div>
  )
}
