import { useState } from 'react'
import ExportDialog from './components/ExportDialog'
import LabelsTab from './components/LabelsTab'
import PreviewTab from './components/PreviewTab'
import SettingsTab from './components/SettingsTab'
import { Button, Spinner } from './components/ui'
import { inTauri } from './lib/api'
import { isStale, useStore, type Tab } from './store'

const TABS: { id: Tab; label: string }[] = [
  { id: 'labels', label: 'Labels' },
  { id: 'settings', label: 'Settings' },
  { id: 'preview', label: 'Preview' },
]

export default function App() {
  const { tab, setTab, labels, layout, busy, optimize, notice, setNotice } = useStore()
  const stale = useStore(isStale)
  const [exporting, setExporting] = useState(false)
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
          <Button variant="primary" onClick={() => void optimize()} disabled={!canOptimize}>
            {busy === 'optimize' ? <><Spinner /> Optimizing…</> : 'Optimize'}
          </Button>
          <Button onClick={() => setExporting(true)} disabled={!canExport} title={stale ? 'Re-run Optimize first' : undefined}>Export PDF…</Button>
        </div>
      </header>

      {!inTauri() && (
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
        {tab === 'settings' && <SettingsTab />}
        {tab === 'preview' && <PreviewTab />}
      </main>

      {exporting && <ExportDialog onClose={() => setExporting(false)} />}
    </div>
  )
}
