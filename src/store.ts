import { create } from 'zustand'
import { api, errorText } from './lib/api'
import { forgetThumbnail } from './lib/thumbs'
import type { ExportReport, LabelInput, Layout, Settings } from './lib/types'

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
  pageCount: number
  boxSource: string
  warnings: string[]
}

export const effW = (l: Label) => l.overrideW ?? l.detectedW
export const effH = (l: Label) => l.overrideH ?? l.detectedH

export const defaultSettings: Settings = {
  sheet: {
    width: 210,
    height: 297,
    margins: { top: 5, right: 5, bottom: 5, left: 5 },
    printerMargins: { top: 4, right: 4, bottom: 4, left: 4 },
    respectPrinterArea: false,
  },
  spacingX: 2,
  spacingY: 2,
  minDistance: 0,
  allowRotation: true,
  effort: 'balanced',
  preferPracticalCutting: true,
  preferGrouping: true,
  allowMixedPages: true,
}

export type Tab = 'labels' | 'settings' | 'preview'
export type Notice = { kind: 'error' | 'info'; text: string } | null

export const toInput = (l: Label): LabelInput => ({
  id: l.id,
  width: effW(l),
  height: effH(l),
  quantity: l.quantity,
  canRotate: l.canRotate,
  required: l.required,
  path: l.path,
})

/** Everything that changes the computed layout. */
const signature = (labels: Label[], settings: Settings) => JSON.stringify([labels.map(toInput), settings])

interface State {
  tab: Tab
  labels: Label[]
  settings: Settings
  layout: Layout | null
  layoutSig: string | null
  page: number
  busy: 'optimize' | 'export' | 'import' | null
  notice: Notice
  nextId: number

  setTab: (t: Tab) => void
  setPage: (p: number) => void
  setNotice: (n: Notice) => void
  addPaths: (paths: string[]) => Promise<void>
  replacePath: (id: number, path: string) => Promise<void>
  removeLabel: (id: number) => void
  updateLabel: (id: number, patch: Partial<Label>) => void
  setSettings: (fn: (s: Settings) => Settings) => void
  resetSettings: () => void
  optimize: () => Promise<void>
  exportPdf: (outputPath: string) => Promise<ExportReport | null>
}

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

  setTab: (tab) => set({ tab }),
  setPage: (page) => set({ page }),
  setNotice: (notice) => set({ notice }),

  addPaths: async (paths) => {
    const known = new Set(get().labels.map((l) => l.path))
    const pdfs = paths.filter((p) => /\.pdf$/i.test(p) && !known.has(p))
    if (pdfs.length === 0) {
      if (paths.length > 0) set({ notice: { kind: 'info', text: 'Only new PDF files can be added.' } })
      return
    }
    set({ busy: 'import', notice: null })
    try {
      const results = await api.inspect(pdfs)
      const errors: string[] = []
      let nextId = get().nextId
      const added: Label[] = []
      for (const r of results) {
        if (!r.info) { errors.push(`${r.name}: ${r.error}`); continue }
        added.push({
          id: nextId++, path: r.path, name: r.name,
          detectedW: r.info.widthMm, detectedH: r.info.heightMm, overrideW: null, overrideH: null,
          quantity: 1, canRotate: true, required: true,
          pageCount: r.info.pageCount, boxSource: r.info.boxSource, warnings: r.info.warnings,
        })
      }
      set((s) => ({
        labels: [...s.labels, ...added], nextId,
        notice: errors.length ? { kind: 'error', text: errors.join('\n') } : null,
      }))
    } catch (e) {
      set({ notice: { kind: 'error', text: errorText(e) } })
    } finally {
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
      })
    } catch (e) {
      set({ notice: { kind: 'error', text: errorText(e) } })
    }
  },

  removeLabel: (id) => set((s) => ({ labels: s.labels.filter((l) => l.id !== id) })),
  updateLabel: (id, patch) => set((s) => ({ labels: s.labels.map((l) => (l.id === id ? { ...l, ...patch } : l)) })),
  setSettings: (fn) => set((s) => ({ settings: fn(s.settings) })),
  resetSettings: () => set({ settings: defaultSettings }),

  optimize: async () => {
    const { labels, settings } = get()
    if (!labels.some((l) => l.quantity > 0)) {
      set({ notice: { kind: 'info', text: 'Add at least one label with a quantity above zero.' } })
      return
    }
    set({ busy: 'optimize', notice: null })
    try {
      const layout = await api.optimize(labels.map(toInput), settings)
      set({ layout, layoutSig: signature(labels, settings), page: 0, tab: 'preview' })
    } catch (e) {
      set({ notice: { kind: 'error', text: errorText(e) } })
    } finally {
      set({ busy: null })
    }
  },

  exportPdf: async (outputPath) => {
    const { labels, settings, layout } = get()
    if (!layout) return null
    set({ busy: 'export', notice: null })
    try {
      return await api.exportPdf({ labels: labels.map(toInput), settings, pages: layout.pages, placements: layout.placements, outputPath })
    } catch (e) {
      set({ notice: { kind: 'error', text: errorText(e) } })
      return null
    } finally {
      set({ busy: null })
    }
  },
}))

export const isStale = (s: Pick<State, 'layout' | 'layoutSig' | 'labels' | 'settings'>) =>
  !!s.layout && s.layoutSig !== signature(s.labels, s.settings)

export const LABEL_COLORS = ['#e8684a', '#4a90d9', '#3fae6a', '#d9a21b', '#8e6fd1', '#14a0a0', '#d9558f', '#7a8a99']
export const colorFor = (id: number) => LABEL_COLORS[id % LABEL_COLORS.length]
export const fmt = (n: number) => String(+n.toFixed(1))
