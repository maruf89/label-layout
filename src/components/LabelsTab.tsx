import { useState } from 'react'
import { open } from '@tauri-apps/plugin-dialog'
import { useFileDrop } from '../lib/filedrop'
import { describeWhitespace } from '../lib/whitespace'
import { colorFor, effH, effW, fmt, labelView, useStore, type Label } from '../store'
import LibraryPicker from './LibraryPicker'
import Thumb from './Thumb'
import { Button, NumField } from './ui'
import { WhitespaceDialog } from './WhitespaceEditor'

function Row({ l }: { l: Label }) {
  const { updateLabel, removeLabel, replacePath, saveLabelToLibrary, duplicateLabel } = useStore()
  const inLibrary = useStore((s) => !!l.libraryId && s.library.some((i) => i.id === l.libraryId))
  const [wsOpen, setWsOpen] = useState(false)
  const overridden = l.overrideW !== null || l.overrideH !== null
  const replace = async () => {
    const f = await open({ multiple: false, filters: [{ name: 'PDF', extensions: ['pdf'] }] })
    if (typeof f === 'string') void replacePath(l.id, f)
  }
  return (
    <tr className="border-t border-slate-100 align-middle">
      <td className="py-2 pl-4 pr-3"><Thumb path={l.path} color={colorFor(l.id)} view={labelView(l)} {...(l.layers.length ? { box: 'h-16 w-44', maxPx: 480 } : {})} /></td>
      <td className="max-w-[260px] py-2 pr-3">
        <div className="truncate text-sm font-medium text-slate-900" title={l.path}>{l.name}</div>
        <div className="text-xs text-slate-500">
          detected {fmt(l.detectedW)} × {fmt(l.detectedH)} mm{l.boxSource !== 'MediaBox' ? ` · ${l.boxSource}` : ''}
        </div>
        {l.warnings.map((w, i) => <div key={i} className="mt-0.5 text-xs text-amber-600">⚠ {w}</div>)}
        {l.layers.some((x) => x.role === 'product') && (
          <label className="mt-1 flex items-center gap-1.5 text-xs text-slate-500">Product
            <select className="min-w-0 flex-1 rounded border border-slate-300 bg-white px-1.5 py-1 text-xs text-slate-900" value={l.layer ?? ''}
              onChange={(e) => { const layer = e.target.value || null; const base = l.name.split(' · ')[0]; updateLabel(l.id, { layer, name: layer ? `${base} · ${layer}` : base }) }}
              title="The product layer of this artwork to print">
              <option value="">as saved in the file</option>
              {l.layers.filter((x) => x.role === 'product').map((x) => <option key={x.name} value={x.name}>{x.name}</option>)}
            </select>
          </label>
        )}
        {l.layers.filter((x) => x.role === 'variable').map((v) => (
          <label key={v.name} className="mt-1 flex items-center gap-1.5 text-xs text-slate-500">
            <span className="w-16 shrink-0 truncate" title={v.name}>{v.name}</span>
            <input className="min-w-0 flex-1 rounded border border-slate-300 bg-white px-1.5 py-1 text-xs text-slate-900" value={l.variables[v.name] ?? ''}
              placeholder={v.text.trim() || 'text to print'} onChange={(e) => updateLabel(l.id, { variables: { ...l.variables, [v.name]: e.target.value } })} />
          </label>
        ))}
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
        {l.required ? (
          <NumField className="w-20" integer min={0} max={100000} value={l.maxExtra} onChange={(n) => updateLabel(l.id, { maxExtra: n })} />
        ) : <span className="text-xs text-slate-400">= quantity</span>}
      </td>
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
        <button onClick={() => setWsOpen(true)} title="Blank space inside the label's edge; it may overlap the paper margin"
          className="rounded-md border border-slate-300 bg-white px-2 py-1.5 text-xs text-slate-600 hover:bg-slate-50">
          {describeWhitespace(l.whitespace)}
        </button>
        {wsOpen && (
          <WhitespaceDialog title={`White space · ${l.name}`} path={l.path} view={labelView(l)} artW={l.detectedW} artH={l.detectedH} cellW={effW(l)} cellH={effH(l)}
            initial={l.whitespace} onCancel={() => setWsOpen(false)}
            onSave={(whitespace) => { updateLabel(l.id, { whitespace }); setWsOpen(false) }} />
        )}
      </td>
      <td className="py-2 pr-3">
        <label className="inline-flex cursor-pointer items-center gap-2 text-sm text-slate-600">
          <input type="checkbox" checked={l.canRotate} onChange={(e) => updateLabel(l.id, { canRotate: e.target.checked })} className="h-4 w-4 accent-indigo-600" />
          {l.canRotate ? 'Can rotate' : 'Locked'}
        </label>
      </td>
      <td className="whitespace-nowrap py-2 pr-4 text-right">
        <Button variant="ghost" onClick={() => void saveLabelToLibrary(l.id)}
          title={inLibrary ? 'Write this label\'s name, size, quantity and white space back to its library entry' : 'Keep this label in the library for other jobs'}>
          {inLibrary ? 'Update library' : 'Save to library'}
        </Button>
        {l.layers.length > 0 && <Button variant="ghost" onClick={() => duplicateLabel(l.id)} title="Add this PDF again, for another product or batch">Duplicate</Button>}
        <Button variant="ghost" onClick={replace}>Replace</Button>
        <Button variant="danger" onClick={() => removeLabel(l.id)} title="Remove">✕</Button>
      </td>
    </tr>
  )
}

export default function LabelsTab() {
  const { labels, addPaths, busy } = useStore()
  const [dragging, setDragging] = useState(false)
  const [picking, setPicking] = useState(false)

  useFileDrop(addPaths, setDragging)

  const pick = async () => {
    const f = await open({ multiple: true, filters: [{ name: 'PDF labels', extensions: ['pdf'] }] })
    if (Array.isArray(f)) void addPaths(f)
    else if (typeof f === 'string') void addPaths([f])
  }

  const total = labels.reduce((n, l) => n + (l.required ? l.quantity : 0), 0)
  const extra = labels.reduce((n, l) => n + (l.required ? l.maxExtra : l.quantity), 0)
  const fill = useStore((s) => s.settings.fillLeftover)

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
          <span role="button" onClick={(e) => { e.stopPropagation(); setPicking(true) }}
            className="mt-4 rounded-md border border-slate-300 bg-white px-3 py-1.5 text-sm font-medium text-slate-700 hover:bg-slate-50">or add from your library</span>
          {busy === 'import' && <div className="mt-3 text-sm text-indigo-600">Reading PDFs…</div>}
        </button>
      ) : (
        <>
          <div className="flex items-center justify-between">
            <div className="text-sm text-slate-600">
              <b className="text-slate-900">{labels.length}</b> label type{labels.length === 1 ? '' : 's'} · <b className="text-slate-900">{total}</b> required
              {extra > 0 && <> · up to <b className="text-slate-900">{extra}</b> extra copies for leftover space{!fill && ' (off in Settings)'}</>}
            </div>
            <div className="flex gap-2">
              <Button onClick={() => setPicking(true)}>From library…</Button>
              <Button onClick={pick} disabled={busy === 'import'}>＋ Add PDFs</Button>
            </div>
          </div>
          <div className={`flex-1 overflow-auto rounded-xl border bg-white shadow-sm transition ${dragging ? 'border-indigo-500 ring-2 ring-indigo-200' : 'border-slate-200'}`}>
            <table className="w-full text-left">
              <thead className="sticky top-0 bg-slate-50 text-xs uppercase tracking-wide text-slate-500">
                <tr>
                  <th className="py-2 pl-4 pr-3 font-medium"></th>
                  <th className="py-2 pr-3 font-medium">Label</th>
                  <th className="py-2 pr-3 font-medium">Size</th>
                  <th className="py-2 pr-3 font-medium">Quantity</th>
                  <th className="py-2 pr-3 font-medium" title="Required labels: extra copies allowed in leftover space. Optional fillers: their quantity is the cap.">Up to extra</th>
                  <th className="py-2 pr-3 font-medium">Use as</th>
                  <th className="py-2 pr-3 font-medium" title="Blank space inside the label's edge, which may overlap the paper margin">White space</th>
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
      {picking && <LibraryPicker onClose={() => setPicking(false)} />}
    </div>
  )
}
