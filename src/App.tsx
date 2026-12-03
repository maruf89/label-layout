import { useEffect, useState } from 'react'
import { open, save } from '@tauri-apps/plugin-dialog'
import ExportDialog from './components/ExportDialog'
import LabelsTab from './components/LabelsTab'
import LibraryTab from './components/LibraryTab'
import PreviewTab from './components/PreviewTab'
import SettingsTab from './components/SettingsTab'
import TemplateTab from './components/TemplateTab'
import { Button, Spinner } from './components/ui'
import { api, errorText, inTauri } from './lib/api'
import { isWeb } from './lib/platform'
import { isStale, projectName, useStore, type Tab } from './store'

const TABS: { id: Tab; label: string }[] = [
  { id: 'labels', label: 'Labels' },
  { id: 'library', label: 'Library' },
  { id: 'template', label: 'Template' },
  { id: 'settings', label: 'Settings' },
  { id: 'preview', label: 'Preview' },
]

export default function App() {
  const { tab, setTab, labels, layout, busy, optimize, notice, setNotice, projectPath, copyFiles, saveProject, openProject, newProject, refreshLibrary, applyDefaultPreset } = useStore()
  const stale = useStore(isStale)
  const [exporting, setExporting] = useState(false)
  const [askCopy, setAskCopy] = useState<string | null>(null)
  const filters = [{ name: 'Label Layout project', extensions: ['labellayout'] }]

  const saveAs = async () => {
    const path = await save({ filters, defaultPath: projectPath ?? 'labels.labellayout' })
    if (path) setAskCopy(path) // first save of a file: ask whether to make it portable
  }
  const saveNow = async () => {
    if (projectPath) await saveProject(projectPath, copyFiles)
    else await saveAs()
  }
  const openNow = async () => {
    const f = await open({ multiple: false, filters })
    if (typeof f === 'string') await openProject(f)
  }
  useEffect(() => { void refreshLibrary() }, [refreshLibrary])
  useEffect(() => { void applyDefaultPreset() }, [applyDefaultPreset])
  // Another program can open this page with ?job=<id> (load that job and show its preview) or
  // ?sku=<sku> (show the library at the artwork for it).
  useEffect(() => {
    const query = new URLSearchParams(isWeb ? window.location.search : '')
    const id = query.get('job'), sku = query.get('sku')
    if (!id && !sku) return
    history.replaceState(null, '', window.location.pathname)
    if (id) api.loadJob(id).then((job) => useStore.getState().loadJob(job)).catch((e) => setNotice({ kind: 'error', text: errorText(e) }))
    else if (sku) void useStore.getState().openSku(sku)
  }, [setNotice])
  const canOptimize = labels.some((l) => l.quantity > 0) && busy !== 'optimize'
  const canExport = !!layout && layout.placements.length > 0 && !stale

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center gap-6 border-b border-slate-200 bg-white px-5 py-2.5">
        <div className="text-[15px] font-semibold tracking-tight text-slate-900">🏷️ Label Layout</div>
        <nav className="flex gap-1">
          {TABS.map((t) => (
            <button
              key={t.id} onClick={() => setTab(t.id)}
              className={`rounded-md px-3 py-1.5 text-sm font-medium transition ${tab === t.id ? 'bg-slate-900 text-white' : 'text-slate-600 hover:bg-slate-100'}`}
            >{t.label}{t.id === 'preview' && stale ? ' •' : ''}</button>
          ))}
        </nav>
        <div className="ml-auto flex items-center gap-2">
          <span className="mr-1 max-w-[180px] truncate text-xs text-slate-500" title={projectPath ?? undefined}>{projectName(projectPath) ?? 'Unsaved project'}</span>
          <Button variant="ghost" onClick={newProject} disabled={busy !== null} title="Start an empty project">New</Button>
          <Button variant="ghost" onClick={() => void openNow()} disabled={busy !== null}>Open…</Button>
          <Button variant="ghost" onClick={() => void saveNow()} disabled={busy !== null || labels.length === 0}>Save</Button>
          <Button variant="ghost" onClick={() => void saveAs()} disabled={busy !== null || labels.length === 0}>Save as…</Button>
          <div className="mx-1 h-5 w-px bg-slate-200" />
          <Button variant="primary" onClick={() => void optimize()} disabled={!canOptimize}>
            {busy === 'optimize' ? <><Spinner /> Optimizing…</> : 'Optimize'}
          </Button>
          <Button onClick={() => setExporting(true)} disabled={!canExport} title={stale ? 'Re-run Optimize first' : undefined}>Export PDF…</Button>
        </div>
      </header>

      {!inTauri() && !isWeb && (
        <div className="bg-amber-100 px-5 py-2 text-sm text-amber-900">
          Running in a plain browser: PDF features need the desktop shell. Start it with <code>npm run tauri dev</code>.
        </div>
      )}
      {notice && (
        <div className={`flex items-start gap-3 px-5 py-2 text-sm ${notice.kind === 'error' ? 'bg-red-50 text-red-800' : 'bg-sky-50 text-sky-800'}`}>
          <div className="flex-1 whitespace-pre-line">{notice.text}</div>
          <button onClick={() => setNotice(null)} className="opacity-60 hover:opacity-100">✕</button>
        </div>
      )}

      <main className="min-h-0 flex-1 overflow-auto">
        {tab === 'labels' && <LabelsTab />}
        {tab === 'library' && <LibraryTab />}
        {tab === 'template' && <TemplateTab />}
        {tab === 'settings' && <SettingsTab />}
        {tab === 'preview' && <PreviewTab />}
      </main>

      {exporting && <ExportDialog onClose={() => setExporting(false)} />}
      {askCopy && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-4" onMouseDown={() => setAskCopy(null)}>
          <div className="w-full max-w-md rounded-2xl bg-white p-6 shadow-2xl" onMouseDown={(e) => e.stopPropagation()}>
            <h2 className="text-lg font-semibold">Make this project portable?</h2>
            <p className="mt-2 text-sm text-slate-600">
              Copy the label PDFs into a folder next to the project file, so you can move or share the project without losing them.
              Otherwise the project points at the PDFs where they are now.
            </p>
            <div className="mt-6 flex justify-end gap-2">
              <Button onClick={() => setAskCopy(null)}>Cancel</Button>
              <Button onClick={() => { const p = askCopy; setAskCopy(null); void saveProject(p, false) }}>Keep files where they are</Button>
              <Button variant="primary" onClick={() => { const p = askCopy; setAskCopy(null); void saveProject(p, true) }}>Copy PDFs</Button>
            </div>
          </div>
        </div>
      )}
    </div>
  )
}
