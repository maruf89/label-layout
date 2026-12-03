export interface LayerInfo { name: string; role: 'visible' | 'hidden' | 'variable' | 'caption' | 'product'; on: boolean; text: string }
export interface Artwork {
  id: string; name: string; detectedW: number; detectedH: number; pageCount: number
  layers: LayerInfo[]
  /** Product layer name -> the SKU it stands for, where the names differ. */
  layerSkus: Record<string, string>
  /** The layers chosen as variables: a job fills them by layer name. Chosen in the screens or with `setVariables`. */
  variableLayers: string[]
  path: string; missing: boolean
}
export interface JobLabel {
  /** Artwork id. */
  artwork: string
  /** The product to print: found through `layerSkus`, or a product layer with exactly this name. */
  sku?: string
  /** Alternatively, a product layer name. */
  layer?: string
  quantity?: number
  /** Text for the artwork's variable layers (`artwork.variableLayers`), by layer name, e.g. `{ 'batch-date': '01/12/2027' }`. A variable not given stays hidden; a name the artwork has not chosen is refused. */
  variables?: Record<string, string>
  name?: string
  /** A filler: `quantity` is its cap; it takes leftover space only, never opens a page, never displaces a required label. Feature `fillers`. */
  optional?: boolean
  /** Required labels only: extra copies that may fill leftover space (at most 1000). Feature `fillers`. */
  maxExtra?: number
}
export interface Job {
  labels: JobLabel[]
  /** A settings preset saved in the screens; ignored when `settings` is given. Neither: defaults. */
  preset?: string
  settings?: unknown
  includeSummary?: boolean
  /** Overrides how the sheet settings fill leftover space: not at all, in job order (skipping what does not fit), or best fit. */
  fill?: 'off' | 'priority' | 'bestFit'
}
export interface JobResult {
  id: string; createdAt: string
  exports: {
    id: string; at: string; file: string; pages: number
    /** One per label line, in copies placed. `sku` is null for artwork without product layers. */
    labels: { sku: string | null; layer: string | null; name: string | null; required: number; extra: number; fillers: number }[]
  }[]
}
export interface PluginSettings { variableNames: string[] }
export interface PluginInfo {
  name: string; version: string; api: number
  /** Additions to test for (absent on older versions): `fillers`, `skuSessions`, `jobResults`, `preview`, `presets`. */
  features?: string[]
  /** Constants are fixed layer names; every other layer is a variable (if chosen) or a product. */
  vocabulary: { constants: Record<string, string>; captionSuffix: string }
  settings: PluginSettings
}
export class LabelLayoutError extends Error { status: number }
export interface Client {
  info(): Promise<PluginInfo>
  artwork(): Promise<{ items: Artwork[]; warnings: string[] }>
  addArtwork(pdf: Uint8Array, fileName: string): Promise<Artwork>
  replaceArtwork(id: string, pdf: Uint8Array, fileName: string): Promise<Artwork>
  setSkus(id: string, layerToSku: Record<string, string>): Promise<Artwork>
  setVariables(id: string, names: string[]): Promise<Artwork>
  settings(): Promise<PluginSettings>
  setSettings(settings: PluginSettings): Promise<PluginSettings>
  presets(): Promise<{ presets: string[]; default: string | null }>
  preset(name: string): Promise<Record<string, unknown>>
  savePreset(name: string, settings: unknown): Promise<{ name: string }>
  deletePreset(name: string): Promise<unknown>
  setDefaultPreset(name: string | null): Promise<{ default: string | null }>
  print(job: Job): Promise<{ pdf: Buffer; pages: number; labels: number }>
  openJob(job: Job): Promise<{ id: string; url: string }>
  openScreens(opts?: { sku?: string }): Promise<{ url: string }>
  jobResult(id: string): Promise<JobResult>
  preview(artwork: string, sku: string): Promise<Buffer>
}
export function createClient(options: { url: string; key: string; fetch?: typeof fetch }): Client
