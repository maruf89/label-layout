import { useEffect, useState } from 'react'
import { open } from '@tauri-apps/plugin-dialog'
import { downloadDir } from '@tauri-apps/api/path'
import type { ExportReport } from '../lib/types'
import { useStore } from '../store'
import { Button, Spinner } from './ui'

export default function ExportDialog({ onClose }: { onClose: () => void }) {
  const { exportPdf, busy, layout } = useStore()
  const [folder, setFolder] = useState('')
  const [name, setName] = useState('labels.pdf')
  const [report, setReport] = useState<ExportReport | null>(null)

  useEffect(() => { downloadDir().then(setFolder).catch(() => {}) }, [])

  const choose = async () => {
    const f = await open({ directory: true, defaultPath: folder || undefined })
    if (typeof f === 'string') setFolder(f)
  }

  const run = async () => {
    const sep = folder.includes('\\') && !folder.includes('/') ? '\\' : '/'
    const file = /\.pdf$/i.test(name) ? name : `${name}.pdf`
    const r = await exportPdf(`${folder.replace(/[\\/]$/, '')}${sep}${file}`)
    if (r) setReport(r)
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-4" onMouseDown={onClose}>
      <div className="w-full max-w-lg rounded-2xl bg-white p-6 shadow-2xl" onMouseDown={(e) => e.stopPropagation()}>
        {!report ? (
          <>
            <h2 className="text-lg font-semibold">Export PDF</h2>
            <p className="mt-1 text-sm text-slate-500">{layout?.pages} sheet(s), {layout?.placements.length} labels. Artwork stays vector; nothing is scaled.</p>
            <div className="mt-5 space-y-4">
              <div>
                <div className="mb-1 text-xs font-medium text-slate-500">Destination folder</div>
                <div className="flex gap-2">
                  <input value={folder} onChange={(e) => setFolder(e.target.value)} className="min-w-0 flex-1 rounded-md border border-slate-300 px-2 py-1.5 text-sm" />
                  <Button onClick={choose}>Choose…</Button>
                </div>
              </div>
              <div>
                <div className="mb-1 text-xs font-medium text-slate-500">File name</div>
                <input value={name} onChange={(e) => setName(e.target.value)} className="w-full rounded-md border border-slate-300 px-2 py-1.5 text-sm" />
              </div>
            </div>
            <div className="mt-6 flex justify-end gap-2">
              <Button onClick={onClose}>Cancel</Button>
              <Button variant="primary" onClick={run} disabled={!folder || !name.trim() || busy === 'export'}>
                {busy === 'export' ? <><Spinner /> Exporting…</> : 'Export'}
              </Button>
            </div>
          </>
        ) : (
          <>
            <h2 className="text-lg font-semibold text-emerald-700">✓ Exported and verified</h2>
            <p className="mt-1 break-all text-sm text-slate-600">{report.path}</p>
            <ul className="mt-4 space-y-1.5 text-sm text-slate-700">
              {report.checks.map((c, i) => <li key={i} className="flex gap-2"><span className="text-emerald-600">✓</span>{c}</li>)}
            </ul>
            {report.warnings.length > 0 && <div className="mt-3 text-xs text-amber-700">{report.warnings.map((w, i) => <div key={i}>⚠ {w}</div>)}</div>}
            <p className="mt-3 text-xs text-slate-500">Print at 100% / “Actual size”. Turn off “fit to page” in the print dialog.</p>
            <div className="mt-5 flex justify-end"><Button variant="primary" onClick={onClose}>Done</Button></div>
          </>
        )}
      </div>
    </div>
  )
}
