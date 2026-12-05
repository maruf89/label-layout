import { useEffect, useState } from 'react'
import { open } from '@tauri-apps/plugin-dialog'
import { downloadDir } from '@tauri-apps/api/path'
import { api, errorText } from '../lib/api'
import { isWeb } from '../lib/platform'
import { renderSheetPng } from '../lib/png'
import { pdfToJpgs } from '../lib/jpg'
import type { ExportReport } from '../lib/types'
import { cleanStem, recallExport, rememberExport } from '../lib/exportMemory'
import { projectName, toInput, useStore } from '../store'
import { Button, Spinner } from './ui'

export default function ExportDialog({ onClose }: { onClose: () => void }) {
  const { exportPdf, busy, layout, labels, settings, setNotice, projectPath } = useStore()
  const remembered = recallExport(projectPath)
  const [summary, setSummary] = useState(false)
  const [png, setPng] = useState(false)
  const [jpg, setJpg] = useState(false)
  const [jpgFiles, setJpgFiles] = useState<string[]>([])
  const [pngFiles, setPngFiles] = useState<string[]>([])
  const [working, setWorking] = useState(false)
  const [folder, setFolder] = useState(remembered?.folder ?? '')
  const [name, setName] = useState(remembered?.stem ?? (projectName(projectPath) ?? 'labels'))
  const [report, setReport] = useState<ExportReport | null>(null)

  useEffect(() => { if (!remembered?.folder) downloadDir().then(setFolder).catch(() => {}) }, []) // eslint-disable-line react-hooks/exhaustive-deps

  const choose = async () => {
    const f = await open({ directory: true, defaultPath: folder || undefined })
    if (typeof f === 'string') setFolder(f)
  }

  const run = async () => {
    const sep = folder.includes('\\') && !folder.includes('/') ? '\\' : '/'
    const file = `${cleanStem(name)}.pdf`
    const base = `${folder.replace(/[\\/]$/, '')}${sep}`
    const r = await exportPdf(`${base}${file}`, summary)
    if (!r) return
    rememberExport(projectPath, { folder, stem: cleanStem(name) })
    setReport(r)
    if (jpg && layout) {
      setWorking(true)
      try {
        const stem = file.replace(/\.pdf$/i, '')
        const written: string[] = []
        // From the verified PDF itself, so the JPG shows exactly what the PDF prints (no summary page).
        await pdfToJpgs(await api.readPdf(r.path), layout.pages, async (bytes, n) => {
          const path = `${base}${stem}-sheet-${n}.jpg`
          await api.writePng(path, bytes)
          written.push(path)
        })
        setJpgFiles(written)
      } catch (e) {
        setNotice({ kind: 'error', text: `The PDF was exported, but the JPG failed: ${errorText(e)}` })
      } finally {
        setWorking(false)
      }
    }
    if (png && layout) {
      setWorking(true)
      try {
        const stem = file.replace(/\.pdf$/i, '')
        const written: string[] = []
        // Marks for the current settings, exactly as the PDF exporter draws them.
        const fresh = { ...layout, marks: (await api.checkLayout(labels.map(toInput), settings, layout.placements)).marks }
        for (let pg = 0; pg < layout.pages; pg++) {
          const bytes = await renderSheetPng(fresh, labels, settings, pg)
          const path = `${base}${stem}-sheet-${pg + 1}.png`
          await api.writePng(path, bytes)
          written.push(path)
        }
        setPngFiles(written)
      } catch (e) {
        setNotice({ kind: 'error', text: `The PDF was exported, but the preview image failed: ${errorText(e)}` })
      } finally {
        setWorking(false)
      }
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-4" onMouseDown={onClose}>
      <div className="w-full max-w-lg rounded-2xl bg-white p-6 shadow-2xl" onMouseDown={(e) => e.stopPropagation()}>
        {!report ? (
          <>
            <h2 className="text-lg font-semibold">Export PDF</h2>
            <p className="mt-1 text-sm text-slate-500">{layout?.pages} sheet(s), {layout?.placements.length} labels. Artwork stays vector; nothing is scaled.</p>
            <div className="mt-5 space-y-4">
              {isWeb ? <p className="text-sm text-slate-500">The file is saved to your browser's downloads.</p> : (
                <div>
                  <div className="mb-1 text-xs font-medium text-slate-500">Destination folder</div>
                  <div className="flex gap-2">
                    <input value={folder} onChange={(e) => setFolder(e.target.value)} className="min-w-0 flex-1 rounded-md border border-slate-300 px-2 py-1.5 text-sm" />
                    <Button onClick={choose}>Choose…</Button>
                  </div>
                </div>
              )}
              <div>
                <div className="mb-1 text-xs font-medium text-slate-500">File name</div>
                <div className="flex items-stretch overflow-hidden rounded-md border border-slate-300 focus-within:border-indigo-500 focus-within:ring-1 focus-within:ring-indigo-500">
                  <input aria-label="File name" value={name} onChange={(e) => setName(e.target.value.replace(/[\\/]/g, '').replace(/\.pdf$/i, ''))}
                    className="min-w-0 flex-1 px-2 py-1.5 text-sm outline-none" />
                  <span className="select-none bg-slate-100 px-2 py-1.5 text-sm text-slate-500">.pdf</span>
                </div>
              </div>
              <div className="space-y-1 border-t border-slate-100 pt-3">
                <label className="flex items-start gap-2 text-sm text-slate-700">
                  <input type="checkbox" checked={summary} onChange={(e) => setSummary(e.target.checked)} className="mt-1 h-4 w-4 accent-indigo-600" />
                  <span>Add a summary page<span className="block text-xs text-slate-500">Counts per label and per sheet, as an extra last page. Don't print it with the sheets.</span></span>
                </label>
                <label className="flex items-start gap-2 text-sm text-slate-700">
                  <input type="checkbox" checked={jpg} onChange={(e) => setJpg(e.target.checked)} className="mt-1 h-4 w-4 accent-indigo-600" />
                  <span>Also save a 300 dpi JPG of each sheet<span className="block text-xs text-slate-500">For printing where the PDF gives trouble. Print at 100%.</span></span>
                </label>
                <label className="flex items-start gap-2 text-sm text-slate-700">
                  <input type="checkbox" checked={png} onChange={(e) => setPng(e.target.checked)} className="mt-1 h-4 w-4 accent-indigo-600" />
                  <span>Also save a preview image (PNG) of each sheet<span className="block text-xs text-slate-500">A raster proof for quick sharing; the PDF stays vector.</span></span>
                </label>
              </div>
            </div>
            <div className="mt-6 flex justify-end gap-2">
              <Button onClick={onClose}>Cancel</Button>
              <Button variant="primary" onClick={run} disabled={!folder || !cleanStem(name) || busy === 'export' || working}>
                {busy === 'export' || working ? <><Spinner /> Exporting…</> : 'Export'}
              </Button>
            </div>
          </>
        ) : (
          <>
            <h2 className="text-lg font-semibold text-emerald-700">✓ Exported and verified</h2>
            <p className="mt-1 break-all text-sm text-slate-600">{isWeb ? `${report.path.split('/').pop()} (in your downloads)` : report.path}</p>
            <ul className="mt-4 space-y-1.5 text-sm text-slate-700">
              {report.checks.map((c, i) => <li key={i} className="flex gap-2"><span className="text-emerald-600">✓</span>{c}</li>)}
            </ul>
            {working && <p className="mt-3 text-sm text-slate-500">Rendering images…</p>}
            {jpgFiles.length > 0 && <p className="mt-3 break-all text-xs text-slate-500">JPG: {jpgFiles.join(', ')}</p>}
            {pngFiles.length > 0 && <p className="mt-3 break-all text-xs text-slate-500">Preview image{pngFiles.length > 1 ? 's' : ''}: {pngFiles.join(', ')}</p>}
            {report.warnings.length > 0 && <div className="mt-3 text-xs text-amber-700">{report.warnings.map((w, i) => <div key={i}>⚠ {w}</div>)}</div>}
            <p className="mt-3 text-xs text-slate-500">Print at 100% / “Actual size”. Turn off “fit to page” in the print dialog.</p>
            <div className="mt-5 flex justify-end"><Button variant="primary" onClick={onClose}>Done</Button></div>
          </>
        )}
      </div>
    </div>
  )
}
