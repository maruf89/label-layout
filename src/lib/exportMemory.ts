/** Remembers where and under what name a job was last exported, per project file. */
export interface ExportTarget { folder: string; stem: string }

const KEY = 'label-layout.exportTargets'
const UNSAVED = ''

/** The name without a `.pdf` extension and without anything that would change the folder. */
export const cleanStem = (name: string) => name.replace(/[\\/]/g, '').replace(/\.pdf\s*$/i, '').trim()

function readAll(): Record<string, ExportTarget> {
  try { return JSON.parse(localStorage.getItem(KEY) ?? '{}') ?? {} } catch { return {} }
}

export function recallExport(projectPath: string | null): ExportTarget | null {
  const t = readAll()[projectPath ?? UNSAVED]
  return t && typeof t.folder === 'string' && typeof t.stem === 'string' ? t : null
}

export function rememberExport(projectPath: string | null, target: ExportTarget) {
  try {
    const all = readAll()
    all[projectPath ?? UNSAVED] = target
    localStorage.setItem(KEY, JSON.stringify(all))
  } catch { /* remembering is a convenience only */ }
}

/** Splits an absolute file path into folder and stem. */
export function splitExportPath(path: string): ExportTarget {
  const i = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'))
  return { folder: i >= 0 ? path.slice(0, i) : '', stem: cleanStem(path.slice(i + 1)) }
}
