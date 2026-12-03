import { useEffect, useMemo, useState } from 'react'
import { ask, open } from '@tauri-apps/plugin-dialog'
import { useFileDrop } from '../lib/filedrop'
import type { LibraryItem } from '../lib/types'
import { describeWhitespace } from '../lib/whitespace'
import { artworkForSku, canBeVariable } from '../lib/layers'
import { fmt, useStore } from '../store'
import Thumb from './Thumb'
import { allTags, hasTag, TagFilter, TagInput } from './tags'
import { Button, NumField, Row, Segmented } from './ui'
import { WhitespaceDialog } from './WhitespaceEditor'

const sizeOf = (it: LibraryItem) => [it.overrideW ?? it.detectedW, it.overrideH ?? it.detectedH] as const

type Sort = 'name' | 'newest' | 'size'

const ROLE_TEXT: Record<string, string> = { visible: 'always shown', hidden: 'never shown', variable: 'variable', caption: 'caption', product: 'product (SKU)' }

/** Search + tag filter state shared by the library tab and the picker. */
export function useLibraryFilter(items: LibraryItem[]) {
  const [query, setQuery] = useState('')
  const [tags, setTags] = useState<string[]>([])
  const [untagged, setUntagged] = useState(false)
  const [sort, setSort] = useState<Sort>('name')
  const tagList = useMemo(() => allTags(items.map((i) => i.tags)), [items])
  const shown = useMemo(() => {
    const q = query.trim().toLowerCase()
    const out = items.filter((it) =>
      (!q || it.name.toLowerCase().includes(q) || it.notes.toLowerCase().includes(q) || it.tags.some((t) => t.toLowerCase().includes(q)))
      && tags.every((t) => hasTag(it.tags, t)) && (!untagged || it.tags.length === 0))
    const area = (it: LibraryItem) => sizeOf(it)[0] * sizeOf(it)[1]
    return out.sort((a, b) => sort === 'newest' ? b.addedAt - a.addedAt || a.name.localeCompare(b.name)
      : sort === 'size' ? area(b) - area(a) : a.name.localeCompare(b.name, undefined, { sensitivity: 'base', numeric: true }))
  }, [items, query, tags, untagged, sort])
  const toggleTag = (t: string) => setTags((cur) => (hasTag(cur, t) ? cur.filter((x) => x.toLowerCase() !== t.toLowerCase()) : [...cur, t]))
  const clear = () => { setTags([]); setUntagged(false) }
  return { query, setQuery, tags, sort, setSort, tagList, shown, toggleTag, clear, untagged, setUntagged }
}

function Detail({ it, onClose }: { it: LibraryItem; onClose: () => void }) {
  const { libraryUpdate, libraryReplace, libraryRemove, addFromLibrary, library, labels } = useStore()
  const [wsOpen, setWsOpen] = useState(false)
  const suggestions = useMemo(() => allTags(library.map((i) => i.tags)).map((t) => t.tag), [library])
  const [w, h] = sizeOf(it)
  const overridden = it.overrideW !== null || it.overrideH !== null
  const inJob = labels.some((l) => l.libraryId === it.id)

  const replace = async () => {
    const f = await open({ multiple: false, filters: [{ name: 'PDF', extensions: ['pdf'] }] })
    if (typeof f === 'string') void libraryReplace(it.id, f)
  }
  const remove = async () => {
    const used = labels.some((l) => l.path === it.path)
    const ok = await ask(
      `Remove "${it.name}" from the library?${used ? '\n\nThe current job uses this PDF and will lose it.' : ''}\n\nProjects that point at the library's copy will need Replace to find their PDF again.`,
      { title: 'Remove from library', kind: 'warning' })
    if (ok) { await libraryRemove([it.id]); onClose() }
  }

  return (
    <aside className="w-[380px] shrink-0 space-y-4 overflow-y-auto border-l border-slate-200 bg-white p-5">
      <div className="flex items-start justify-between gap-2">
        <h3 className="text-sm font-semibold text-slate-900">Label details</h3>
        <button onClick={onClose} className="text-slate-400 hover:text-slate-700" title="Close">✕</button>
      </div>
      <div className="flex justify-center"><Thumb path={it.path} box="h-40 w-full" maxPx={600} /></div>
      {it.missing && <div className="rounded bg-red-50 p-2 text-xs text-red-700">The library's copy of this PDF is missing. Use Replace PDF to restore it.</div>}
      {it.warnings.map((m, i) => <div key={i} className="text-xs text-amber-600">⚠ {m}</div>)}

      <label className="block space-y-1 text-xs text-slate-500">Name
        <input value={it.name} onChange={(e) => libraryUpdate(it.id, { name: e.target.value })}
          className="w-full rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none focus:ring-1 focus:ring-indigo-500" />
      </label>
      <div className="space-y-1 text-xs text-slate-500">Tags
        <TagInput tags={it.tags} suggestions={suggestions} onChange={(tags) => libraryUpdate(it.id, { tags })} />
      </div>

      <div className="space-y-2 rounded-lg border border-slate-200 p-3">
        <div className="text-xs font-semibold uppercase tracking-wide text-slate-500">Defaults when added to a job</div>
        <Row label="Quantity"><NumField className="w-24" integer min={0} max={100000} value={it.quantity} onChange={(n) => libraryUpdate(it.id, { quantity: n })} /></Row>
        <Row label="Use as">
          <Segmented value={it.required ? 'req' : 'opt'} onChange={(v) => libraryUpdate(it.id, { required: v === 'req' })}
            options={[{ value: 'req', label: 'Required' }, { value: 'opt', label: 'Filler' }]} />
        </Row>
        {it.required && <Row label="Up to extra copies"><NumField className="w-24" integer min={0} max={100000} value={it.maxExtra} onChange={(n) => libraryUpdate(it.id, { maxExtra: n })} /></Row>}
        <Row label="Rotation">
          <label className="inline-flex cursor-pointer items-center gap-2 text-sm text-slate-600">
            <input type="checkbox" checked={it.canRotate} onChange={(e) => libraryUpdate(it.id, { canRotate: e.target.checked })} className="h-4 w-4 accent-indigo-600" />
            {it.canRotate ? 'Can rotate' : 'Locked'}
          </label>
        </Row>
      </div>

      {(it.layers ?? []).length > 0 && (
        <div className="space-y-2 rounded-lg border border-slate-200 p-3">
          <div className="text-xs font-semibold uppercase tracking-wide text-slate-500">Layers</div>
          {(it.layers ?? []).map((l) => {
            const isVariable = l.role === 'variable'
            return (
              <div key={l.name} className="flex items-center gap-2 text-sm">
                <span className="min-w-0 flex-1 truncate text-slate-800" title={l.name}>{l.name}</span>
                {(l.role === 'visible' || l.role === 'hidden' || l.role === 'caption') && (
                  <span className="shrink-0 rounded bg-slate-100 px-1.5 py-0.5 text-[11px] text-slate-500">{ROLE_TEXT[l.role]}</span>
                )}
                {l.role !== 'visible' && l.role !== 'hidden' && l.role !== 'caption' && (
                  <label className={`flex shrink-0 items-center gap-1 text-xs ${canBeVariable(l) ? 'cursor-pointer text-slate-600' : 'text-slate-300'}`}
                    title={canBeVariable(l) ? 'Its text is filled in when printing, by this layer name' : 'Only a layer with live text can be a variable'}>
                    <input type="checkbox" className="h-3.5 w-3.5 accent-indigo-600" aria-label={`${l.name} is a variable`} checked={isVariable} disabled={!canBeVariable(l)}
                      onChange={(e) => { const cur = it.variableLayers ?? []; libraryUpdate(it.id, { variableLayers: e.target.checked ? [...cur, l.name] : cur.filter((n) => n !== l.name) }) }} />
                    variable
                  </label>
                )}
                {l.role === 'product' && (
                  <input aria-label={`SKU for ${l.name}`} placeholder="SKU" value={(it.layerSkus ?? {})[l.name] ?? ''}
                    onChange={(e) => { const m = { ...(it.layerSkus ?? {}) }; if (e.target.value) m[l.name] = e.target.value; else delete m[l.name]; libraryUpdate(it.id, { layerSkus: m }) }}
                    className="w-28 shrink-0 rounded border border-slate-300 bg-white px-1.5 py-1 text-xs text-slate-900" />
                )}
              </div>
            )
          })}
          <p className="text-xs text-slate-500">Tick the layers whose text is filled in when printing (a date, a lot). Every other layer is a product and stands for the SKU of the same name; type a SKU where the names differ.</p>
        </div>
      )}

      <div className="space-y-2 rounded-lg border border-slate-200 p-3">
        <div className="text-xs font-semibold uppercase tracking-wide text-slate-500">Size</div>
        <div className="flex items-center gap-1.5">
          <NumField className="w-24" value={w} min={1} unit="mm" onChange={(n) => libraryUpdate(it.id, { overrideW: Math.abs(n - it.detectedW) < 0.005 ? null : n })} />
          <span className="text-slate-400">×</span>
          <NumField className="w-24" value={h} min={1} unit="mm" onChange={(n) => libraryUpdate(it.id, { overrideH: Math.abs(n - it.detectedH) < 0.005 ? null : n })} />
          {overridden && <button className="text-xs text-indigo-600 hover:underline" onClick={() => libraryUpdate(it.id, { overrideW: null, overrideH: null })}>reset</button>}
        </div>
        <div className="text-xs text-slate-500">detected {fmt(it.detectedW)} × {fmt(it.detectedH)} mm{it.boxSource !== 'MediaBox' ? ` · ${it.boxSource}` : ''}{overridden ? ' · artwork is centred and cropped, never scaled' : ''}</div>
      </div>

      <div className="space-y-2 rounded-lg border border-slate-200 p-3">
        <div className="flex items-center justify-between">
          <div className="text-xs font-semibold uppercase tracking-wide text-slate-500">White space</div>
          <span className="text-xs text-slate-500">{describeWhitespace(it.whitespace)}</span>
        </div>
        <Button className="w-full" onClick={() => setWsOpen(true)} disabled={it.missing}>Edit white space…</Button>
      </div>
      {wsOpen && (
        <WhitespaceDialog title={`White space · ${it.name}`} path={it.path} artW={it.detectedW} artH={it.detectedH} cellW={w} cellH={h}
          initial={it.whitespace} onCancel={() => setWsOpen(false)}
          onSave={(whitespace) => { libraryUpdate(it.id, { whitespace }); setWsOpen(false) }} />
      )}

      <label className="block space-y-1 text-xs text-slate-500">Notes
        <textarea value={it.notes} rows={3} onChange={(e) => libraryUpdate(it.id, { notes: e.target.value })}
          className="w-full rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none focus:ring-1 focus:ring-indigo-500" />
      </label>

      <div className="flex flex-wrap gap-2 border-t border-slate-100 pt-4">
        <Button variant="primary" onClick={() => addFromLibrary([it.id])} disabled={it.missing}>Add to job</Button>
        <Button onClick={() => void replace()}>Replace PDF…</Button>
        <Button variant="danger" onClick={() => void remove()} title="Remove from library">Remove</Button>
      </div>
      {inJob && <p className="text-xs text-slate-500">Already in the current job. Changes here don't affect labels already added.</p>}
    </aside>
  )
}

/** Plugin-wide: which layer names new artwork takes as variables. */
function VariableNames() {
  const { librarySettings, saveLibrarySettings } = useStore()
  return (
    <div className="flex flex-wrap items-center gap-2 text-xs text-slate-500">
      <span title="New artwork starts with its layers of these names chosen as variables. Each artwork can change its own choice.">Variable layers for new artwork</span>
      <div className="min-w-[260px] max-w-md flex-1">
        <TagInput tags={librarySettings.variableNames} suggestions={[]} placeholder="Layer names, e.g. batch-date" listId="variable-name-suggestions"
          onChange={(names) => void saveLibrarySettings(names)} />
      </div>
    </div>
  )
}

/** Opened for a SKU no artwork holds yet: ask for the artwork, then which of its layers is that SKU. */
function SkuPrompt({ onUpload }: { onUpload: () => void }) {
  const { skuRequest, library, libraryLoaded, libraryUpdate, dismissSku } = useStore()
  const [layer, setLayer] = useState('')
  if (!skuRequest || !libraryLoaded || artworkForSku(library, skuRequest.sku)) return null
  const { sku, artworkId } = skuRequest
  const art = library.find((i) => i.id === artworkId)
  const products = (art?.layers ?? []).filter((l) => l.role === 'product')
  const skus = art?.layerSkus ?? {}
  return (
    <div role="region" aria-label={`Artwork for ${sku}`} className="flex flex-wrap items-center gap-2 rounded-lg border border-amber-300 bg-amber-50 px-3 py-2 text-sm text-amber-900">
      <b>Add artwork for {sku}</b>
      {art && products.length > 0 ? (
        <>
          <span>Which layer of “{art.name}” is it?</span>
          <select aria-label={`Layer for ${sku}`} value={layer} onChange={(e) => setLayer(e.target.value)} className="rounded-md border border-slate-300 bg-white px-2 py-1 text-sm text-slate-900">
            <option value="">Choose a layer…</option>
            {products.map((l) => <option key={l.name} value={l.name}>{l.name}{skus[l.name] ? ` (now ${skus[l.name]})` : ''}</option>)}
          </select>
          <Button variant="primary" disabled={!products.some((l) => l.name === layer)} onClick={() => libraryUpdate(art.id, { layerSkus: { ...skus, [layer]: sku } })}>Connect</Button>
        </>
      ) : art ? <span>“{art.name}” has no product layers, so it cannot be connected to a SKU.</span> : <span>No artwork in the library holds this SKU yet.</span>}
      <div className="ml-auto flex gap-2">
        <Button onClick={onUpload}>Upload PDF…</Button>
        <Button variant="ghost" onClick={dismissSku}>Dismiss</Button>
      </div>
    </div>
  )
}

export default function LibraryTab() {
  const { library, libraryLoaded, skuRequest, refreshLibrary, libraryAdd, libraryBulkTags, libraryRemove, addFromLibrary, busy, setTab } = useStore()
  const f = useLibraryFilter(library)
  const [focus, setFocus] = useState<string | null>(null)
  const [checked, setChecked] = useState<string[]>([])
  const [bulkTag, setBulkTag] = useState('')
  const [dragging, setDragging] = useState(false)

  useEffect(() => { if (!libraryLoaded) void refreshLibrary() }, [libraryLoaded, refreshLibrary])
  useFileDrop(libraryAdd, setDragging)
  // Entries that no longer exist drop out of the selection.
  useEffect(() => {
    setChecked((c) => c.filter((id) => library.some((i) => i.id === id)))
    setFocus((id) => (id && library.some((i) => i.id === id) ? id : null))
  }, [library])

  // Opened for a SKU: select the artwork that holds it, else what was just uploaded for it.
  const wanted = skuRequest ? artworkForSku(library, skuRequest.sku)?.id ?? skuRequest.artworkId : null
  useEffect(() => { if (wanted) setFocus(wanted) }, [wanted])

  const pick = async () => {
    const files = await open({ multiple: true, filters: [{ name: 'PDF labels', extensions: ['pdf'] }] })
    const list = Array.isArray(files) ? files : typeof files === 'string' ? [files] : []
    if (list.length) { const added = await libraryAdd(list); if (added[0]) setFocus(added[0].id) }
  }
  const focused = library.find((i) => i.id === focus) ?? null
  const toggleCheck = (id: string) => setChecked((c) => (c.includes(id) ? c.filter((x) => x !== id) : [...c, id]))
  const allShownChecked = f.shown.length > 0 && f.shown.every((i) => checked.includes(i.id))
  const tagsInSelection = allTags(library.filter((i) => checked.includes(i.id)).map((i) => i.tags))

  const removeChecked = async () => {
    const ok = await ask(`Remove ${checked.length} label${checked.length === 1 ? '' : 's'} from the library?\n\nProjects that point at the library's copies will need Replace to find their PDFs again.`,
      { title: 'Remove from library', kind: 'warning' })
    if (ok) { await libraryRemove(checked); setChecked([]) }
  }
  const addChecked = () => { addFromLibrary(checked); setChecked([]); setTab('labels') }

  return (
    <div className="flex h-full min-h-0">
      <div className="flex min-w-0 flex-1 flex-col gap-3 p-6">
        <SkuPrompt onUpload={() => void pick()} />
        {library.length === 0 && libraryLoaded ? (
          <button onClick={() => void pick()}
            className={`flex flex-1 flex-col items-center justify-center rounded-2xl border-2 border-dashed text-center transition ${dragging ? 'border-indigo-500 bg-indigo-50' : 'border-slate-300 bg-white hover:border-slate-400'}`}>
            <div className="text-5xl">📚</div>
            <div className="mt-3 text-lg font-semibold text-slate-800">Your label library is empty</div>
            <div className="mt-1 max-w-md text-sm text-slate-500">Drop label PDFs here to keep them for later. Each gets a private copy, tags, and default settings you can reuse in any job.</div>
          </button>
        ) : (
          <>
            <VariableNames />
            <div className="flex flex-wrap items-center gap-2">
              <input value={f.query} onChange={(e) => f.setQuery(e.target.value)} placeholder="Search name, tag or notes…"
                className="w-64 rounded-md border border-slate-300 bg-white px-3 py-1.5 text-sm focus:border-indigo-500 focus:outline-none focus:ring-1 focus:ring-indigo-500" />
              <select value={f.sort} onChange={(e) => f.setSort(e.target.value as Sort)} className="rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm">
                <option value="name">Sort: name</option>
                <option value="newest">Sort: newest</option>
                <option value="size">Sort: size</option>
              </select>
              <label className="flex items-center gap-1.5 text-xs text-slate-600">
                <input type="checkbox" className="accent-indigo-600" checked={allShownChecked}
                  onChange={(e) => setChecked(e.target.checked ? [...new Set([...checked, ...f.shown.map((i) => i.id)])] : checked.filter((id) => !f.shown.some((i) => i.id === id)))} />
                select shown
              </label>
              <div className="ml-auto"><Button onClick={() => void pick()} disabled={busy === 'import'}>＋ Add PDFs</Button></div>
            </div>
            <TagFilter tags={f.tagList} selected={f.tags} onToggle={f.toggleTag} onClear={f.clear}
              untagged={{ count: library.filter((i) => i.tags.length === 0).length, active: f.untagged, onToggle: () => f.setUntagged(!f.untagged) }} />

            {checked.length > 0 && (
              <div className="flex flex-wrap items-center gap-2 rounded-lg border border-indigo-200 bg-indigo-50 px-3 py-2 text-sm">
                <b className="text-indigo-900">{checked.length} selected</b>
                <Button variant="primary" onClick={addChecked}>Add to job</Button>
                <input value={bulkTag} onChange={(e) => setBulkTag(e.target.value)} placeholder="Tag…" list="bulk-tags"
                  onKeyDown={(e) => { if (e.key === 'Enter' && bulkTag.trim()) { void libraryBulkTags(checked, [bulkTag], []); setBulkTag('') } }}
                  className="w-32 rounded-md border border-slate-300 bg-white px-2 py-1 text-sm" />
                <datalist id="bulk-tags">{f.tagList.map((t) => <option key={t.tag} value={t.tag} />)}</datalist>
                <Button onClick={() => { void libraryBulkTags(checked, [bulkTag], []); setBulkTag('') }} disabled={!bulkTag.trim()}>Add tag</Button>
                {tagsInSelection.length > 0 && (
                  <select value="" onChange={(e) => e.target.value && void libraryBulkTags(checked, [], [e.target.value])} className="rounded-md border border-slate-300 bg-white px-2 py-1 text-sm">
                    <option value="">Remove tag…</option>
                    {tagsInSelection.map((t) => <option key={t.tag} value={t.tag}>{t.tag} ({t.count})</option>)}
                  </select>
                )}
                <div className="ml-auto flex gap-2">
                  <Button variant="ghost" onClick={() => setChecked([])}>Clear selection</Button>
                  <Button variant="danger" onClick={() => void removeChecked()}>Remove…</Button>
                </div>
              </div>
            )}

            <div className={`min-h-0 flex-1 overflow-auto rounded-xl transition ${dragging ? 'ring-2 ring-indigo-300' : ''}`}>
              {f.shown.length === 0 ? (
                <div className="p-10 text-center text-sm text-slate-500">No labels match.</div>
              ) : (
                <div className="grid grid-cols-[repeat(auto-fill,minmax(190px,1fr))] gap-3">
                  {f.shown.map((it) => {
                    const [w, h] = sizeOf(it)
                    return (
                      <div key={it.id} onClick={() => setFocus(it.id)}
                        className={`group relative cursor-pointer rounded-xl border bg-white p-3 shadow-sm transition hover:shadow ${focus === it.id ? 'border-indigo-500 ring-2 ring-indigo-200' : 'border-slate-200'}`}>
                        <input type="checkbox" checked={checked.includes(it.id)} onClick={(e) => e.stopPropagation()} onChange={() => toggleCheck(it.id)}
                          className={`absolute left-3 top-3 z-10 h-4 w-4 accent-indigo-600 ${checked.includes(it.id) ? '' : 'opacity-0 group-hover:opacity-100'}`} />
                        <Thumb path={it.path} box="h-28 w-full" />
                        <div className="mt-2 truncate text-sm font-medium text-slate-900" title={it.name}>{it.name}</div>
                        <div className="text-xs text-slate-500">{fmt(w)} × {fmt(h)} mm{it.whitespace.top + it.whitespace.right + it.whitespace.bottom + it.whitespace.left > 0 ? ' · white space' : ''}</div>
                        {it.missing && <div className="text-xs text-red-600">PDF missing</div>}
                        {it.tags.length > 0 && (
                          <div className="mt-1.5 flex flex-wrap gap-1">
                            {it.tags.map((t) => <span key={t} className="rounded-full bg-indigo-50 px-1.5 py-0.5 text-[11px] text-indigo-800">{t}</span>)}
                          </div>
                        )}
                        <Button className="mt-2 w-full" onClick={(e) => { e.stopPropagation(); addFromLibrary([it.id]) }} disabled={it.missing}>Add to job</Button>
                      </div>
                    )
                  })}
                </div>
              )}
            </div>
            <p className="text-xs text-slate-500">{library.length} label{library.length === 1 ? '' : 's'} in the library · drop PDFs anywhere here to add them. The library keeps its own copy of each PDF.</p>
          </>
        )}
      </div>
      {focused && <Detail key={focused.id} it={focused} onClose={() => setFocus(null)} />}
    </div>
  )
}
