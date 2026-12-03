import type { LayerInfo, LibraryItem } from './types'

/** Layers with these names are fixed: always shown / never shown. Everything else is chosen by the user. Mirrors crates/pdf-tools/src/layers.rs. */
export const CONSTANT_LAYERS = ['visible', 'hidden']
const CAPTION = '-label'

/** A layer's role, given which layers of its artwork were chosen as variables (mirrors `role` in layers.rs). */
export function layerRole(name: string, variables: string[]): string {
  if (name === 'visible') return 'visible'
  if (name === 'hidden') return 'hidden'
  if (variables.includes(name)) return 'variable'
  if (name.endsWith(CAPTION) && variables.includes(name.slice(0, -CAPTION.length))) return 'caption'
  return 'product'
}

/** Only a layer with live text can be a variable. */
export const canBeVariable = (l: LayerInfo) => !CONSTANT_LAYERS.includes(l.name) && l.text.trim() !== ''

export const variableNames = (layers: LayerInfo[]) => layers.filter((l) => l.role === 'variable').map((l) => l.name)

/** The same choice the server makes when it is told which layers are variables. */
export function withVariables(layers: LayerInfo[], wanted: string[]): { layers: LayerInfo[]; variableLayers: string[] } {
  const variableLayers = layers.filter((l) => wanted.includes(l.name) && canBeVariable(l)).map((l) => l.name)
  return { variableLayers, layers: layers.map((l) => ({ ...l, role: layerRole(l.name, variableLayers) })) }
}

/** The artwork that holds `sku`: a product layer mapped to it or named like it (as `layer_for_sku` in library.rs). */
export function artworkForSku(items: LibraryItem[], sku: string): LibraryItem | undefined {
  return [...items].sort((a, b) => a.name.localeCompare(b.name)).find((it) =>
    (it.layers ?? []).some((l) => l.role === 'product' && (l.name === sku || (it.layerSkus ?? {})[l.name] === sku)))
}
