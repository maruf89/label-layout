import { invoke } from '@tauri-apps/api/core'
import type { ExportReport, ExportRequest, InspectResult, LabelInput, Layout, Settings } from './types'

export const inTauri = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

export const api = {
  inspect: (paths: string[]) => invoke<InspectResult[]>('inspect_pdfs', { paths }),
  readPdf: (path: string) => invoke<ArrayBuffer>('read_pdf_bytes', { path }),
  optimize: (labels: LabelInput[], settings: Settings) => invoke<Layout>('optimize', { labels, settings }),
  exportPdf: (request: ExportRequest) => invoke<ExportReport>('export_pdf', { request }),
}

export const errorText = (e: unknown) => (typeof e === 'string' ? e : e instanceof Error ? e.message : JSON.stringify(e))
