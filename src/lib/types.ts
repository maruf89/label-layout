// Mirrors the JSON produced by the Rust crates (serde, camelCase). Units: millimetres.
// Keep in sync with crates/layout-core/src/model.rs, crates/pdf-tools and crates/app-core.

export interface Margins { top: number; right: number; bottom: number; left: number }

export interface Sheet {
  width: number
  height: number
  margins: Margins
  printerMargins: Margins
  respectPrinterArea: boolean
}

export type Effort = 'fast' | 'balanced' | 'thorough'

export interface Settings {
  sheet: Sheet
  spacingX: number
  spacingY: number
  minDistance: number
  allowRotation: boolean
  effort: Effort
  preferPracticalCutting: boolean
  preferGrouping: boolean
  allowMixedPages: boolean
}

export interface LabelSpec {
  id: number
  width: number
  height: number
  quantity: number
  canRotate: boolean
  required: boolean
}
export interface LabelInput extends LabelSpec { path: string | null }

export interface Placement {
  labelId: number
  copy: number
  page: number
  x: number
  y: number
  w: number
  h: number
  rotated: boolean
  required: boolean
}

export interface LabelCount { labelId: number; required: number; extra: number; rotated: number }
export interface PageStats {
  page: number
  counts: LabelCount[]
  labelArea: number
  utilization: number
  paperUtilization: number
  remainingArea: number
}
export interface Stats {
  totalRequired: number
  placedRequired: number
  placedExtra: number
  rotatedCount: number
  usableAreaPerPage: number
  overallUtilization: number
  perPage: PageStats[]
}
export interface CandidateSummary { name: string; pages: number; rotations: number; guillotine: boolean; chosen: boolean }
export interface Layout {
  pages: number
  placements: Placement[]
  unplaced: { labelId: number; copy: number; reason: string }[]
  stats: Stats
  strategy: string
  candidates: CandidateSummary[]
  warnings: string[]
}

export interface PdfInfo {
  pageCount: number
  widthMm: number
  heightMm: number
  rotation: number
  userUnit: number
  boxSource: string
  warnings: string[]
}
export interface InspectResult { path: string; name: string; info: PdfInfo | null; error: string | null }

export interface ExportRequest {
  labels: LabelInput[]
  settings: Settings
  pages: number
  placements: Placement[]
  outputPath: string
}
export interface ExportReport {
  path: string
  pages: number
  placements: number
  bytes: number
  checks: string[]
  warnings: string[]
}
