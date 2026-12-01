import { useEffect, useState } from 'react'
import { useStore } from '../store'
import { fmt } from '../store'
import Thumb from './Thumb'
import { TagFilter } from './tags'
import { Button } from './ui'
import { Modal } from './WhitespaceEditor'
import { useLibraryFilter } from './LibraryTab'

/** Choose labels from the library to add to the current job. */
export default function LibraryPicker({ onClose }: { onClose: () => void }) {
  const { library, libraryLoaded, refreshLibrary, addFromLibrary, setTab } = useStore()
  const f = useLibraryFilter(library)
  const [sel, setSel] = useState<string[]>([])
  useEffect(() => { if (!libraryLoaded) void refreshLibrary() }, [libraryLoaded, refreshLibrary])
  const toggle = (id: string) => setSel((s) => (s.includes(id) ? s.filter((x) => x !== id) : [...s, id]))
  const add = () => { addFromLibrary(sel); onClose() }

  return (
    <Modal title="Add from library" onClose={onClose} wide>
      {library.length === 0 ? (
        <div className="space-y-3 py-6 text-center text-sm text-slate-500">
          <div>Your library is empty.</div>
          <Button onClick={() => { onClose(); setTab('library') }}>Open the Library</Button>
        </div>
      ) : (
        <div className="space-y-3">
          <input autoFocus value={f.query} onChange={(e) => f.setQuery(e.target.value)} placeholder="Search name, tag or notes…"
            className="w-full rounded-md border border-slate-300 bg-white px-3 py-1.5 text-sm focus:border-indigo-500 focus:outline-none focus:ring-1 focus:ring-indigo-500" />
          <TagFilter tags={f.tagList} selected={f.tags} onToggle={f.toggleTag} onClear={f.clear} />
          <div className="max-h-[50vh] overflow-y-auto rounded-lg border border-slate-200">
            {f.shown.length === 0 && <div className="p-6 text-center text-sm text-slate-500">No labels match.</div>}
            {f.shown.map((it) => (
              <label key={it.id} className={`flex cursor-pointer items-center gap-3 border-b border-slate-100 px-3 py-2 last:border-0 hover:bg-slate-50 ${it.missing ? 'opacity-50' : ''}`}>
                <input type="checkbox" className="h-4 w-4 accent-indigo-600" disabled={it.missing} checked={sel.includes(it.id)} onChange={() => toggle(it.id)} />
                <Thumb path={it.path} box="h-12 w-16" />
                <div className="min-w-0 flex-1">
                  <div className="truncate text-sm font-medium text-slate-900">{it.name}</div>
                  <div className="text-xs text-slate-500">{fmt(it.overrideW ?? it.detectedW)} × {fmt(it.overrideH ?? it.detectedH)} mm · qty {it.quantity}</div>
                </div>
                <div className="flex max-w-[40%] flex-wrap justify-end gap-1">
                  {it.tags.map((t) => <span key={t} className="rounded-full bg-indigo-50 px-1.5 py-0.5 text-[11px] text-indigo-800">{t}</span>)}
                </div>
              </label>
            ))}
          </div>
          <div className="flex items-center justify-between">
            <Button variant="ghost" onClick={() => setSel(f.shown.filter((i) => !i.missing).map((i) => i.id))}>Select shown</Button>
            <div className="flex gap-2">
              <Button onClick={onClose}>Cancel</Button>
              <Button variant="primary" onClick={add} disabled={sel.length === 0}>Add {sel.length || ''} to job</Button>
            </div>
          </div>
        </div>
      )}
    </Modal>
  )
}
