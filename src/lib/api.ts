import { invoke } from '@tauri-apps/api/core'
import type { DefaultPreset, LibrarySettings, LoadedJob, AddReport, Analysis, ExportReport, ExportRequest, InspectResult, LabelInput, Layout, LibraryEntry, LibraryItem, LibraryList, LoadResult, Placement, ProjectFile, SaveResult, Settings, TemplateReport, TemplateRequest } from './types'

export const inTauri = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

export const api = {
  inspect: (paths: string[]) => invoke<InspectResult[]>('inspect_pdfs', { paths }),
  readPdf: (path: string) => invoke<ArrayBuffer>('read_pdf_bytes', { path }),
  previewLabel: (path: string, layer: string | null, texts: Record<string, string>, variableLayers: string[]) => invoke<ArrayBuffer>('preview_label', { path, layer, texts, variableLayers }),
  loadJob: (id: string) => invoke<LoadedJob>('load_job', { id }),
  optimize: (labels: LabelInput[], settings: Settings) => invoke<Layout>('optimize', { labels, settings }),
  exportPdf: (request: ExportRequest, job: string | null) => invoke<ExportReport>('export_pdf', { request, job }),
  reoptimize: (labels: LabelInput[], settings: Settings, pinned: Placement[]) => invoke<Layout>('reoptimize', { labels, settings, pinned }),
  checkLayout: (labels: LabelInput[], settings: Settings, placements: Placement[]) => invoke<Analysis>('check_layout', { labels, settings, placements }),
  saveProject: (path: string, project: ProjectFile, copyFiles: boolean) => invoke<SaveResult>('save_project', { path, project, copyFiles }),
  loadProject: (path: string) => invoke<LoadResult>('load_project', { path }),
  listPresets: () => invoke<string[]>('list_presets'),
  savePreset: (name: string, settings: Settings) => invoke<string>('save_preset', { name, settings }),
  loadPreset: (name: string) => invoke<Settings>('load_preset', { name }),
  deletePreset: (name: string) => invoke<void>('delete_preset', { name }),
  defaultPreset: () => invoke<DefaultPreset | null>('default_preset'),
  setDefaultPreset: (name: string | null) => invoke<void>('set_default_preset', { name }),
  libraryList: () => invoke<LibraryList>('library_list'),
  librarySettings: () => invoke<LibrarySettings>('library_settings'),
  librarySaveSettings: (settings: LibrarySettings) => invoke<LibrarySettings>('library_save_settings', { settings }),
  libraryAdd: (paths: string[]) => invoke<AddReport>('library_add', { paths }),
  libraryUpdate: (entry: LibraryEntry) => invoke<LibraryItem>('library_update', { entry }),
  libraryRemove: (ids: string[]) => invoke<void>('library_remove', { ids }),
  libraryReplace: (id: string, path: string) => invoke<LibraryItem>('library_replace', { id, path }),
  libraryBulkTags: (ids: string[], add: string[], remove: string[]) => invoke<LibraryItem[]>('library_bulk_tags', { ids, add, remove }),
  recommendTemplates: (settings: Settings, request: TemplateRequest) => invoke<TemplateReport>('recommend_templates', { settings, request }),
  writeSvg: (path: string, content: string) => invoke<void>('write_svg', { path, content }),
  writePng: (path: string, bytes: Uint8Array) =>
    invoke<void>('write_png', bytes, { headers: { path: encodeURIComponent(path) } }),
}

export const errorText = (e: unknown) => (typeof e === 'string' ? e : e instanceof Error ? e.message : JSON.stringify(e))
