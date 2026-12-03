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

export type CutMode = 'none' | 'separators' | 'cropMarks' | 'fullLines'

export interface CutSettings {
  mode: CutMode
  thickness: number
  color: string
  markLength: number
  markOffset: number
  outline: boolean
  hideInMargins: boolean
}

export interface Rect { x: number; y: number; w: number; h: number }
/** A straight cutting mark on one sheet. */
export interface Mark { page: number; x1: number; y1: number; x2: number; y2: number }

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
  cut: CutSettings
  bleed: number
  fillLeftover: boolean
  autoFill: boolean
}

export interface LabelSpec {
  id: number
  width: number
  height: number
  quantity: number
  canRotate: boolean
  required: boolean
  maxExtra: number
  /** Blank space inside the trim per side (label orientation); may overlap the paper margin. */
  whitespace: Margins
}
export interface LabelInput extends LabelSpec { path: string | null; name: string | null; layer?: string | null; texts?: Record<string, string>; variableLayers?: string[] }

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
  marks: Mark[]
  usable: Rect
  /** How far a label's white space may reach into the margin on each side. */
  overhangLimit?: Margins
  gapX: number
  gapY: number
  pages: number
  placements: Placement[]
  unplaced: { labelId: number; copy: number; reason: string }[]
  stats: Stats
  strategy: string
  candidates: CandidateSummary[]
  warnings: string[]
}

/** One layer of layered artwork. Roles: visible, hidden, variable, caption, product (a SKU). */
export interface LayerInfo { name: string; role: string; on: boolean; text: string }

export interface PdfInfo {
  pageCount: number
  widthMm: number
  heightMm: number
  rotation: number
  userUnit: number
  boxSource: string
  warnings: string[]
  layers?: LayerInfo[]
}
export interface InspectResult { path: string; name: string; info: PdfInfo | null; error: string | null }

export interface ExportRequest {
  labels: LabelInput[]
  settings: Settings
  pages: number
  placements: Placement[]
  outputPath: string
  includeSummary: boolean
}

export interface Violation { kind: string; page: number; detail: string }
export interface Analysis { violations: Violation[]; marks: Mark[]; stats: Stats; pages: number }

export interface ProjectLabel {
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
  maxExtra: number
  whitespace?: Margins
  libraryId?: string | null
  layer?: string | null
  variables?: Record<string, string>
}
export interface ProjectFile {
  format: string
  version: number
  labels: ProjectLabel[]
  settings: Settings
  layout: Layout | null
}
export interface SaveResult { paths: [number, string][]; copied: number }
export interface LoadResult { project: ProjectFile; warnings: string[] }
export interface ExportReport {
  path: string
  pages: number
  placements: number
  bytes: number
  checks: string[]
  warnings: string[]
}

/** A label kept in the library: the PDF plus the details used when it is added to a job. */
export interface LibraryEntry {
  id: string
  name: string
  file: string
  detectedW: number
  detectedH: number
  pageCount: number
  boxSource: string
  warnings: string[]
  overrideW: number | null
  overrideH: number | null
  quantity: number
  canRotate: boolean
  required: boolean
  maxExtra: number
  whitespace: Margins
  tags: string[]
  notes: string
  addedAt: number
  layers?: LayerInfo[]
  /** Product layer name -> the SKU it stands for, where the names differ. */
  layerSkus?: Record<string, string>
  /** The layers chosen as variables: their text is filled in at print time, by layer name. */
  variableLayers?: string[]
}
/** Plugin-wide settings of the library. */
export interface LibrarySettings { variableNames: string[] }
export interface LibraryItem extends LibraryEntry { path: string; missing: boolean }
export interface LibraryList { items: LibraryItem[]; warnings: string[] }
export interface AddReport { added: LibraryItem[]; skipped: string[]; existing?: LibraryItem[] }

/** The saved preset the screens start with. */
export interface DefaultPreset { name: string; settings: Settings }

/** A job loaded by another program through the web version's plugin interface. */
export interface LoadedJob {
  id: string
  labels: { item: LibraryItem; layer: string | null; variables: Record<string, string>; quantity: number; name: string; optional: boolean; maxExtra: number }[]
  settings: Settings
}

/** Ranges of acceptable label sizes plus the blank border the artwork will keep. */
export interface TemplateRequest {
  minW: number
  maxW: number
  minH: number
  maxH: number
  whitespace: Margins
  /** Locked width / height of the label; null/absent = free. */
  ratio?: number | null
}
export interface TemplateOption {
  cols: number
  rows: number
  perSheet: number
  /** Printed turned 90° clockwise on the sheet. */
  rotated: boolean
  /** Label size in its own orientation, mm. */
  width: number
  height: number
  paperUtilization: number
  printableUtilization: number
  /** How far the outer labels reach into each margin (page orientation), mm. */
  marginUse: Margins
  placements: Placement[]
}
export interface TemplateReport {
  options: TemplateOption[]
  plainBestCount: number
  plainBestUtilization: number
  warnings: string[]
}
