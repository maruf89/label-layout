import { create } from 'zustand'
import { api, errorText, inTauri } from './lib/api'
import { isWeb } from './lib/platform'
import { forgetThumbnail, type LabelView } from './lib/thumbs'
import type { ExportReport, LabelInput, LayerInfo, Layout, LibraryEntry, LibraryItem, LibrarySettings, LoadedJob, Margins, Placement, ProjectFile, Settings, TemplateRequest } from './lib/types'
import { defaultSettings, withDefaults } from './lib/settings'
import { variableNames, withVariables } from './lib/layers'
import { noMargins } from './lib/whitespace'

export interface Label {
  id: number
  path: string
  name: string
  detectedW: number
  detectedH: number
  overrideW: number | null
  overrideH: number | null
  quantity: number
  canRotate: boolean
  required: boolean
  /** Required labels: extra copies that may be used to fill leftover space. */
  maxExtra: number
  /** Blank space inside the trim per side (label orientation); may overlap the paper margin. */
  whitespace: Margins
  /** Library entry this label was taken from or saved to. */
  libraryId: string | null
  pageCount: number
  boxSource: string
  warnings: string[]
  /** Layered artwork: its layers, the product layer to show (null = as saved), and the text for variable layers. */
  layers: LayerInfo[]
  layer: string | null
  variables: Record<string, string>
}

export const cleanVariables = (v: Record<string, string>) => Object.fromEntries(Object.entries(v).filter(([, x]) => x.trim() !== ''))
/** What to show of layered artwork; undefined for ordinary PDFs and untouched layered ones. */
export const labelView = (l: Label): LabelView | undefined => {
  const texts = cleanVariables(l.variables)
  return l.layer || Object.keys(texts).length ? { layer: l.layer, texts, variableLayers: variableNames(l.layers) } : undefined
}

export const effW = (l: Label) => l.overrideW ?? l.detectedW
export const effH = (l: Label) => l.overrideH ?? l.detectedH

export { defaultSettings, withDefaults }

export type Tab = 'labels' | 'library' | 'template' | 'settings' | 'preview'
export type Notice = { kind: 'error' | 'info'; text: string } | null

export const toInput = (l: Label): LabelInput => ({
  id: l.id,
  width: effW(l),
  height: effH(l),
  quantity: l.quantity,
  canRotate: l.canRotate,
  required: l.required,
  maxExtra: l.maxExtra,
  whitespace: l.whitespace,
  path: l.path,
  name: l.name,
  layer: l.layer,
  texts: cleanVariables(l.variables),
  variableLayers: variableNames(l.layers),
})

/** Everything that changes the computed layout. */
const signature = (labels: Label[], settings: Settings) => JSON.stringify([labels.map(toInput), settings])

export const pKey = (p: Pick<Placement, 'labelId' | 'copy'>) => `${p.labelId}-${p.copy}`
const baseName = (p: string) => p.split(/[\\/]/).pop() ?? p

interface State {
  tab: Tab
  labels: Label[]
  settings: Settings
  layout: Layout | null
  layoutSig: string | null
  page: number
  busy: 'optimize' | 'export' | 'import' | 'project' | null
  notice: Notice
  nextId: number
  /** Placements the user fixed by hand; "re-optimize the rest" keeps them where they are. */
  pinned: string[]
  projectPath: string | null
  copyFiles: boolean
  presets: string[]
  /** Undo / redo of hand edits to the current layout. */
  past: Snapshot[]
  future: Snapshot[]
  library: LibraryItem[]
  libraryLoaded: boolean
  /** Set when the screens were opened for one SKU; `artworkId` is what was uploaded for it since. */
  skuRequest: { sku: string; artworkId: string | null } | null
  openSku: (sku: string) => Promise<void>
  dismissSku: () => void
  /** Plugin-wide: the layer names that new artwork takes as variables. */
  librarySettings: LibrarySettings
  saveLibrarySettings: (variableNames: string[]) => Promise<void>
  /** Inputs of the template maker (kept while you switch tabs). */
  template: TemplateRequest
  setTemplate: (patch: Partial<TemplateRequest>) => void

  setTab: (t: Tab) => void
  setPage: (p: number) => void
  setNotice: (n: Notice) => void
  addPaths: (paths: string[]) => Promise<void>
  replacePath: (id: number, path: string) => Promise<void>
  removeLabel: (id: number) => void
  /** Adds the same PDF again (for another product layer or batch). */
  duplicateLabel: (id: number) => void
  /** Replaces the job with one sent by another program, then lays it out for preview. */
  loadJob: (job: LoadedJob) => void
  /** The job the screens were opened for; its exports are recorded for the host. */
  jobId: string | null
  updateLabel: (id: number, patch: Partial<Label>) => void
  setSettings: (fn: (s: Settings) => Settings) => void
  resetSettings: () => void
  /** The preset the screens and new projects start with. */
  defaultPreset: string | null
  defaultSettings: Settings
  /** At start: reads the default preset and applies it unless something else has set the settings. */
  applyDefaultPreset: () => Promise<void>
  clearDefaultPreset: () => Promise<void>
  optimize: () => Promise<void>
  exportPdf: (outputPath: string, includeSummary: boolean) => Promise<ExportReport | null>

  /** Applies hand-made changes if (and only if) the result is valid. */
  editPlacements: (next: Placement[], pin: string[], coalesce?: string) => Promise<boolean>
  undo: () => void
  redo: () => void
  togglePin: (key: string) => void
  reoptimizeRest: () => Promise<void>

  saveProject: (path: string, copyFiles: boolean) => Promise<void>
  openProject: (path: string) => Promise<void>
  newProject: () => void

  refreshPresets: () => Promise<void>
  savePreset: (name: string) => Promise<void>
  loadPreset: (name: string) => Promise<void>
  deletePreset: (name: string) => Promise<void>

  refreshLibrary: () => Promise<void>
  libraryAdd: (paths: string[]) => Promise<LibraryItem[]>
  libraryUpdate: (id: string, patch: Partial<LibraryEntry>) => void
  libraryRemove: (ids: string[]) => Promise<void>
  libraryReplace: (id: string, path: string) => Promise<void>
  libraryBulkTags: (ids: string[], add: string[], remove: string[]) => Promise<void>
  addFromLibrary: (ids: string[]) => void
  /** Saves a job label to the library, or writes its details back to the entry it came from. */
  saveLabelToLibrary: (labelId: number) => Promise<void>
}

/** A restorable state of the layout (for undo / redo). */
export interface Snapshot { layout: Layout; pinned: string[]; layoutSig: string | null }
const HISTORY_LIMIT = 100
const lastEdit = { tag: '', at: 0 }
/** Paths whose PDFs are currently being read by addPaths. */
const importing = new Set<string>()
const pendingLibrary = new Map<string, ReturnType<typeof setTimeout>>()

const labelFromLibrary = (it: LibraryItem, id: number): Label => ({
  id, path: it.path, name: it.name, detectedW: it.detectedW, detectedH: it.detectedH,
  overrideW: it.overrideW, overrideH: it.overrideH, quantity: it.quantity, canRotate: it.canRotate,
  required: it.required, maxExtra: it.maxExtra, whitespace: it.whitespace, libraryId: it.id,
  pageCount: it.pageCount, boxSource: it.boxSource, warnings: it.warnings,
  layers: it.layers ?? [], layer: null, variables: {},
})

export const useStore = create<State>((set, get) => ({
  tab: 'labels',
  labels: [],
  settings: defaultSettings,
  layout: null,
  layoutSig: null,
  page: 0,
  busy: null,
  notice: null,
  nextId: 1,
  pinned: [],
  projectPath: null,
  jobId: null,
  copyFiles: false,
  presets: [],
  past: [],
  future: [],
  library: [],
  libraryLoaded: false,
  skuRequest: null,
  openSku: async (sku) => {
    set({ tab: 'library', skuRequest: { sku, artworkId: null } })
    await get().refreshLibrary()
  },
  dismissSku: () => set({ skuRequest: null }),
  librarySettings: { variableNames: ['batch-date', 'batch-ref'] },
  saveLibrarySettings: async (variableNames) => {
    try { set({ librarySettings: await api.librarySaveSettings({ variableNames }) }) }
    catch (e) { set({ notice: { kind: 'error', text: errorText(e) } }) }
  },
  template: { minW: 40, maxW: 100, minH: 30, maxH: 100, whitespace: { top: 2, right: 2, bottom: 2, left: 2 } },
  setTemplate: (patch) => set((s) => ({ template: { ...s.template, ...patch } })),

  setTab: (tab) => set({ tab }),
  setPage: (page) => set({ page }),
  setNotice: (notice) => set({ notice }),

  addPaths: async (paths) => {
    const known = new Set(get().labels.map((l) => l.path))
    // Skip files already in the job *and* files another call is still reading: a file dropped
    // twice in quick succession (or reported by two drop listeners) must become one label.
    const pdfs = [...new Set(paths)].filter((p) => /\.pdf$/i.test(p) && !known.has(p) && !importing.has(p))
    if (pdfs.length === 0) {
      if (paths.length > 0) set({ notice: { kind: 'info', text: 'Only new PDF files can be added.' } })
      return
    }
    pdfs.forEach((p) => importing.add(p))
    set({ busy: 'import', notice: null })
    try {
      const results = await api.inspect(pdfs)
      const errors: string[] = []
      // Read the state again: it may have changed while the PDFs were being inspected.
      let nextId = get().nextId
      const have = new Set(get().labels.map((l) => l.path))
      const added: Label[] = []
      for (const r of results) {
        if (!r.info) { errors.push(`${r.name}: ${r.error}`); continue }
        if (have.has(r.path)) continue
        added.push({
          id: nextId++, path: r.path, name: r.name,
          detectedW: r.info.widthMm, detectedH: r.info.heightMm, overrideW: null, overrideH: null,
          quantity: 1, canRotate: true, required: true, maxExtra: 0, whitespace: noMargins, libraryId: null,
          pageCount: r.info.pageCount, boxSource: r.info.boxSource, warnings: r.info.warnings,
          layers: r.info.layers ?? [], layer: null, variables: {},
        })
      }
      set((s) => ({
        labels: [...s.labels, ...added], nextId,
        notice: errors.length ? { kind: 'error', text: errors.join('\n') } : null,
      }))
    } catch (e) {
      set({ notice: { kind: 'error', text: errorText(e) } })
    } finally {
      pdfs.forEach((p) => importing.delete(p))
      set({ busy: null })
    }
  },

  replacePath: async (id, path) => {
    try {
      const [r] = await api.inspect([path])
      if (!r.info) { set({ notice: { kind: 'error', text: `${r.name}: ${r.error}` } }); return }
      const old = get().labels.find((l) => l.id === id)
      if (old) forgetThumbnail(old.path)
      const info = r.info
      get().updateLabel(id, {
        path, name: r.name, detectedW: info.widthMm, detectedH: info.heightMm, overrideW: null, overrideH: null,
        pageCount: info.pageCount, boxSource: info.boxSource, warnings: info.warnings,
        layers: info.layers ?? [], layer: null, variables: {},
      })
    } catch (e) {
      set({ notice: { kind: 'error', text: errorText(e) } })
    }
  },

  removeLabel: (id) => set((s) => ({ labels: s.labels.filter((l) => l.id !== id) })),
  duplicateLabel: (id) => set((s) => {
    const i = s.labels.findIndex((l) => l.id === id)
    if (i < 0) return {}
    const copy = { ...s.labels[i], id: s.nextId, variables: { ...s.labels[i].variables } }
    return { labels: [...s.labels.slice(0, i + 1), copy, ...s.labels.slice(i + 1)], nextId: s.nextId + 1 }
  }),
  loadJob: (job) => {
    let nextId = 1
    const labels = job.labels.map((r) => ({ ...labelFromLibrary(r.item, nextId++), quantity: r.quantity, layer: r.layer, variables: r.variables, name: r.name, required: !r.optional, maxExtra: r.maxExtra }))
    set((s) => ({
      labels, nextId, settings: withDefaults(job.settings), layout: null, layoutSig: null, pinned: [], past: [], future: [], page: 0,
      projectPath: null, copyFiles: false, tab: 'labels', notice: null, library: s.library, jobId: job.id,
    }))
    void get().optimize()
  },
  updateLabel: (id, patch) => set((s) => ({ labels: s.labels.map((l) => (l.id === id ? { ...l, ...patch } : l)) })),
  setSettings: (fn) => set((s) => ({ settings: fn(s.settings) })),
  resetSettings: () => set({ settings: defaultSettings }),
  defaultPreset: null,
  defaultSettings,
  applyDefaultPreset: async () => {
    const before = get().settings
    try {
      const d = await api.defaultPreset()
      const start = d ? withDefaults(d.settings) : defaultSettings
      // a job or project that arrived while we were asking keeps its own settings
      set((s) => ({ defaultPreset: d?.name ?? null, defaultSettings: start, settings: s.settings === before && before === defaultSettings ? start : s.settings }))
    } catch (e) {
      if (inTauri() || isWeb) set({ notice: { kind: 'error', text: errorText(e) } })
    }
  },
  clearDefaultPreset: async () => {
    try {
      await api.setDefaultPreset(null)
      set({ defaultPreset: null, defaultSettings })
    } catch (e) { set({ notice: { kind: 'error', text: errorText(e) } }) }
  },

  optimize: async () => {
    const { labels, settings } = get()
    if (!labels.some((l) => l.quantity > 0)) {
      set({ notice: { kind: 'info', text: 'Add at least one label with a quantity above zero.' } })
      return
    }
    set({ busy: 'optimize', notice: null })
    try {
      const layout = await api.optimize(labels.map(toInput), settings)
      set({ layout, layoutSig: signature(labels, settings), page: 0, pinned: [], past: [], future: [], tab: 'preview' })
    } catch (e) {
      set({ notice: { kind: 'error', text: errorText(e) } })
    } finally {
      set({ busy: null })
    }
  },

  exportPdf: async (outputPath, includeSummary) => {
    const { labels, settings, layout } = get()
    if (!layout) return null
    set({ busy: 'export', notice: null })
    try {
      return await api.exportPdf({
        labels: labels.map(toInput), settings, pages: layout.pages, placements: layout.placements, outputPath, includeSummary,
      }, get().jobId)
    } catch (e) {
      set({ notice: { kind: 'error', text: errorText(e) } })
      return null
    } finally {
      set({ busy: null })
    }
  },

  editPlacements: async (next, pin, coalesce) => {
    const { labels, settings, layout, pinned, layoutSig, past } = get()
    if (!layout) return false
    try {
      const a = await api.checkLayout(labels.map(toInput), settings, next)
      if (a.violations.length > 0) {
        set({ notice: { kind: 'info', text: `Not moved: ${a.violations[0].detail}` } })
        return false
      }
      // Quick repeats of the same edit (arrow-key nudges) share one undo step.
      const now = Date.now()
      const merge = !!coalesce && coalesce === lastEdit.tag && now - lastEdit.at < 800 && past.length > 0
      lastEdit.tag = coalesce ?? ''
      lastEdit.at = now
      set({
        layout: { ...layout, placements: next, marks: a.marks, stats: a.stats, pages: Math.max(layout.pages, a.pages) },
        pinned: [...new Set([...pinned, ...pin])],
        past: merge ? past : [...past, { layout, pinned, layoutSig }].slice(-HISTORY_LIMIT),
        future: [],
        notice: null,
      })
      return true
    } catch (e) {
      set({ notice: { kind: 'error', text: errorText(e) } })
      return false
    }
  },

  undo: () => {
    const { past, future, layout, pinned, layoutSig, page } = get()
    const prev = past[past.length - 1]
    if (!prev || !layout) return
    lastEdit.tag = ''
    set({
      layout: prev.layout, pinned: prev.pinned, layoutSig: prev.layoutSig,
      past: past.slice(0, -1), future: [...future, { layout, pinned, layoutSig }],
      page: Math.min(page, Math.max(0, prev.layout.pages - 1)), notice: null,
    })
  },

  redo: () => {
    const { past, future, layout, pinned, layoutSig, page } = get()
    const next = future[future.length - 1]
    if (!next || !layout) return
    lastEdit.tag = ''
    set({
      layout: next.layout, pinned: next.pinned, layoutSig: next.layoutSig,
      past: [...past, { layout, pinned, layoutSig }].slice(-HISTORY_LIMIT), future: future.slice(0, -1),
      page: Math.min(page, Math.max(0, next.layout.pages - 1)), notice: null,
    })
  },

  togglePin: (key) => set((s) => ({ pinned: s.pinned.includes(key) ? s.pinned.filter((k) => k !== key) : [...s.pinned, key] })),

  reoptimizeRest: async () => {
    const { labels, settings, layout, pinned, page, layoutSig, past } = get()
    if (!layout) return
    const fixed = layout.placements.filter((p) => pinned.includes(pKey(p)))
    set({ busy: 'optimize', notice: null })
    try {
      const next = await api.reoptimize(labels.map(toInput), settings, fixed)
      set({
        layout: next, layoutSig: signature(labels, settings), page: Math.min(page, Math.max(0, next.pages - 1)),
        pinned: pinned.filter((k) => next.placements.some((p) => pKey(p) === k)),
        past: [...past, { layout, pinned, layoutSig }].slice(-HISTORY_LIMIT), future: [],
      })
    } catch (e) {
      set({ notice: { kind: 'error', text: errorText(e) } })
    } finally {
      set({ busy: null })
    }
  },

  saveProject: async (path, copyFiles) => {
    const { labels, settings, layout } = get()
    const project: ProjectFile = {
      format: '', version: 0, settings, layout,
      labels: labels.map((l) => ({
        id: l.id, path: l.path, name: l.name, detectedW: l.detectedW, detectedH: l.detectedH,
        overrideW: l.overrideW, overrideH: l.overrideH, quantity: l.quantity, canRotate: l.canRotate,
        required: l.required, maxExtra: l.maxExtra, whitespace: l.whitespace, libraryId: l.libraryId,
        layer: l.layer, variables: l.variables,
      })),
    }
    set({ busy: 'project', notice: null })
    try {
      const r = await api.saveProject(path, project, copyFiles)
      const paths = new Map(r.paths)
      const moved = labels.map((l) => ({ ...l, path: paths.get(l.id) ?? l.path }))
      for (const l of labels) if (paths.get(l.id) && paths.get(l.id) !== l.path) forgetThumbnail(l.path)
      set({
        labels: moved, projectPath: /\.labellayout$/i.test(path) ? path : `${path}.labellayout`, copyFiles,
        layoutSig: layout ? signature(moved, settings) : null,
        notice: { kind: 'info', text: r.copied > 0 ? `Project saved. ${r.copied} PDF(s) copied next to it.` : 'Project saved.' },
      })
    } catch (e) {
      set({ notice: { kind: 'error', text: errorText(e) } })
    } finally {
      set({ busy: null })
    }
  },

  openProject: async (path) => {
    set({ busy: 'project', notice: null, jobId: null })
    try {
      const { project, warnings } = await api.loadProject(path)
      const fresh = await api.inspect(project.labels.map((l) => l.path))
      const labels: Label[] = project.labels.map((pl, i) => {
        const r = fresh[i]
        const info = r?.info
        const l: Label = {
          id: pl.id, path: pl.path, name: pl.name,
          detectedW: info?.widthMm ?? pl.detectedW, detectedH: info?.heightMm ?? pl.detectedH,
          overrideW: pl.overrideW, overrideH: pl.overrideH, quantity: pl.quantity, canRotate: pl.canRotate,
          required: pl.required, maxExtra: pl.maxExtra ?? 0,
          whitespace: pl.whitespace ?? noMargins, libraryId: pl.libraryId ?? null,
          pageCount: info?.pageCount ?? 1, boxSource: info?.boxSource ?? 'MediaBox', warnings: info?.warnings ?? [],
          layers: info?.layers ?? [], layer: pl.layer ?? null, variables: pl.variables ?? {},
        }
        return l
      })
      const settings = withDefaults(project.settings)
      // The saved layout is compared with the *stored* label sizes: if a PDF changed on disk the
      // fresh sizes make it stale and Optimize is required again.
      const stored = project.labels.map((pl): Label => ({
        ...labels.find((l) => l.id === pl.id)!, detectedW: pl.detectedW, detectedH: pl.detectedH,
      }))
      for (const l of labels) forgetThumbnail(l.path)
      set({
        labels, settings, nextId: Math.max(0, ...labels.map((l) => l.id)) + 1,
        layout: project.layout, layoutSig: project.layout ? signature(stored, settings) : null,
        pinned: [], past: [], future: [], page: 0, projectPath: path, copyFiles: false,
        tab: project.layout ? 'preview' : 'labels',
        notice: warnings.length || fresh.some((r) => r.error)
          ? { kind: 'error', text: [...warnings, ...fresh.filter((r) => r.error).map((r) => `${r.name}: ${r.error}`)].join('\n') }
          : null,
      })
    } catch (e) {
      set({ notice: { kind: 'error', text: errorText(e) } })
    } finally {
      set({ busy: null })
    }
  },

  newProject: () => set({
    labels: [], settings: get().defaultSettings, layout: null, layoutSig: null, pinned: [], past: [], future: [], page: 0,
    projectPath: null, copyFiles: false, nextId: 1, tab: 'labels', notice: null, jobId: null,
  }),

  refreshPresets: async () => {
    try { set({ presets: await api.listPresets() }) } catch { /* not running in Tauri */ }
  },
  savePreset: async (name) => {
    try {
      const saved = await api.savePreset(name, get().settings)
      set({ notice: { kind: 'info', text: `Preset "${saved}" saved.` } })
      await get().refreshPresets()
      // saving over the default changes what new projects start with
      if (saved === get().defaultPreset) set({ defaultSettings: get().settings })
    } catch (e) { set({ notice: { kind: 'error', text: errorText(e) } }) }
  },
  loadPreset: async (name) => {
    try {
      const settings = withDefaults(await api.loadPreset(name))
      set({ settings })
      await api.setDefaultPreset(name)
      set({ defaultPreset: name, defaultSettings: settings, notice: { kind: 'info', text: `Preset "${name}" loaded. It will be used from now on.` } })
    } catch (e) { set({ notice: { kind: 'error', text: errorText(e) } }) }
  },
  deletePreset: async (name) => {
    try {
      await api.deletePreset(name); await get().refreshPresets()
      if (name === get().defaultPreset) set({ defaultPreset: null, defaultSettings })
    }
    catch (e) { set({ notice: { kind: 'error', text: errorText(e) } }) }
  },

  refreshLibrary: async () => {
    try {
      const l = await api.libraryList()
      set({ library: l.items, libraryLoaded: true, notice: l.warnings.length ? { kind: 'error', text: l.warnings.join('\n') } : get().notice })
      set({ librarySettings: await api.librarySettings() })
    } catch { /* not running in Tauri */ }
  },

  libraryAdd: async (paths) => {
    const pdfs = paths.filter((p) => /\.pdf$/i.test(p))
    if (pdfs.length === 0) {
      if (paths.length > 0) set({ notice: { kind: 'info', text: 'Only PDF files can be added to the library.' } })
      return []
    }
    set({ busy: 'import', notice: null })
    try {
      const r = await api.libraryAdd(pdfs)
      set((s) => ({
        library: [...s.library, ...r.added],
        // an upload made for a SKU (also one that was already in the library) is what gets connected to it
        skuRequest: s.skuRequest && { ...s.skuRequest, artworkId: (r.added[0] ?? r.existing?.[0])?.id ?? s.skuRequest.artworkId },
        notice: r.skipped.length ? { kind: r.added.length ? 'info' : 'error', text: r.skipped.join('\n') }
          : { kind: 'info', text: `${r.added.length} label${r.added.length === 1 ? '' : 's'} added to the library.` },
      }))
      return r.added
    } catch (e) {
      set({ notice: { kind: 'error', text: errorText(e) } })
      return []
    } finally {
      set({ busy: null })
    }
  },

  // Edits show immediately; they are written to disk shortly after the last change.
  libraryUpdate: (id, patch) => {
    set((s) => ({ library: s.library.map((it) => (it.id !== id ? it : { ...it, ...patch, ...(patch.variableLayers ? withVariables(it.layers ?? [], patch.variableLayers) : {}) })) }))
    clearTimeout(pendingLibrary.get(id))
    pendingLibrary.set(id, setTimeout(async () => {
      pendingLibrary.delete(id)
      const cur = get().library.find((it) => it.id === id)
      if (!cur) return
      try {
        const saved = await api.libraryUpdate(cur)
        if (!pendingLibrary.has(id)) set((s) => ({ library: s.library.map((it) => (it.id === id ? saved : it)) }))
      } catch (e) {
        set({ notice: { kind: 'error', text: errorText(e) } })
      }
    }, 500))
  },

  libraryRemove: async (ids) => {
    // Job labels use the library's own copy of the PDF, so deleting it would break their export.
    const inUse = get().labels.filter((l) => l.libraryId && ids.includes(l.libraryId))
    if (inUse.length > 0) {
      set({ notice: { kind: 'error', text: `Still used by the current job: ${inUse.map((l) => l.name).join(', ')}. Remove ${inUse.length === 1 ? 'it' : 'them'} from the job first.` } })
      return
    }
    try {
      for (const id of ids) { clearTimeout(pendingLibrary.get(id)); pendingLibrary.delete(id) }
      await api.libraryRemove(ids)
      for (const it of get().library.filter((i) => ids.includes(i.id))) forgetThumbnail(it.path)
      set((s) => ({ library: s.library.filter((it) => !ids.includes(it.id)) }))
    } catch (e) { set({ notice: { kind: 'error', text: errorText(e) } }) }
  },

  libraryReplace: async (id, path) => {
    try {
      const saved = await api.libraryReplace(id, path)
      forgetThumbnail(saved.path)
      set((s) => ({
        library: s.library.map((it) => (it.id === id ? saved : it)),
        // Job labels read the same file: take the new size so the layout goes stale instead of cropping silently.
        labels: s.labels.map((l) => (l.libraryId === id
          ? { ...l, detectedW: saved.detectedW, detectedH: saved.detectedH, pageCount: saved.pageCount, boxSource: saved.boxSource, warnings: saved.warnings, layers: saved.layers ?? [] }
          : l)),
      }))
    } catch (e) { set({ notice: { kind: 'error', text: errorText(e) } }) }
  },

  libraryBulkTags: async (ids, add, remove) => {
    try {
      const changed = new Map((await api.libraryBulkTags(ids, add, remove)).map((it) => [it.id, it]))
      set((s) => ({ library: s.library.map((it) => changed.get(it.id) ?? it) }))
    } catch (e) { set({ notice: { kind: 'error', text: errorText(e) } }) }
  },

  addFromLibrary: (ids) => {
    const items = get().library.filter((it) => ids.includes(it.id) && !it.missing)
    if (items.length === 0) return
    let nextId = get().nextId
    const added = items.map((it) => labelFromLibrary(it, nextId++))
    set((s) => ({
      labels: [...s.labels, ...added], nextId,
      notice: { kind: 'info', text: `${added.length} label${added.length === 1 ? '' : 's'} added from the library.` },
    }))
  },

  saveLabelToLibrary: async (labelId) => {
    const l = get().labels.find((x) => x.id === labelId)
    if (!l) return
    const meta = (): Partial<LibraryEntry> => ({
      name: l.name, overrideW: l.overrideW, overrideH: l.overrideH, quantity: l.quantity, canRotate: l.canRotate,
      required: l.required, maxExtra: l.maxExtra, whitespace: l.whitespace,
    })
    try {
      const linked = l.libraryId ? get().library.find((it) => it.id === l.libraryId) : undefined
      if (linked) {
        const saved = await api.libraryUpdate({ ...linked, ...meta() } as LibraryEntry)
        set((s) => ({ library: s.library.map((it) => (it.id === saved.id ? saved : it)), notice: { kind: 'info', text: `Library entry "${saved.name}" updated.` } }))
        return
      }
      const added = await get().libraryAdd([l.path])
      if (added.length === 0) return
      const saved = await api.libraryUpdate({ ...added[0], ...meta() } as LibraryEntry)
      set((s) => ({
        library: s.library.map((it) => (it.id === saved.id ? saved : it)),
        labels: s.labels.map((x) => (x.id === labelId ? { ...x, libraryId: saved.id } : x)),
        notice: { kind: 'info', text: `"${saved.name}" saved to the library.` },
      }))
    } catch (e) { set({ notice: { kind: 'error', text: errorText(e) } }) }
  },
}))

export const projectName = (p: string | null) => (p ? baseName(p).replace(/\.labellayout$/i, '') : null)

export const isStale = (s: Pick<State, 'layout' | 'layoutSig' | 'labels' | 'settings'>) =>
  !!s.layout && s.layoutSig !== signature(s.labels, s.settings)

export const LABEL_COLORS = ['#e8684a', '#4a90d9', '#3fae6a', '#d9a21b', '#8e6fd1', '#14a0a0', '#d9558f', '#7a8a99']
export const colorFor = (id: number) => LABEL_COLORS[id % LABEL_COLORS.length]
export const fmt = (n: number) => String(+n.toFixed(1))
