// Label Layout plugin: client for the host application's BACKEND (Node 18+, no dependencies).
// It talks to the private API (docs/PLUGIN.md), which must never be called from a browser.
//
//   import { createClient } from './client.mjs'
//   const labels = createClient({ url: 'http://label-layout:8091', key: process.env.LABEL_API_KEY })
//   const { pdf } = await labels.print({ labels: [{ artwork, sku: 'alma-rosa-110g', quantity: 24, variables: { 'batch-ref': 'LOT 261201-1' } }] })

export class LabelLayoutError extends Error {
  /** `message` is a plain sentence fit to show a user; `status` is the HTTP status. */
  constructor(message, status) { super(message); this.name = 'LabelLayoutError'; this.status = status }
}

export function createClient({ url, key, fetch = globalThis.fetch }) {
  if (!url || !key) throw new Error('createClient needs the private API address (url) and the API key (key).')
  const base = url.replace(/\/+$/, '')

  async function call(method, path, { json, body, contentType } = {}) {
    const headers = { authorization: `Bearer ${key}` }
    if (json !== undefined) { headers['content-type'] = 'application/json'; body = JSON.stringify(json) }
    else if (contentType) headers['content-type'] = contentType
    let res
    try { res = await fetch(base + path, { method, headers, body }) }
    catch (e) { throw new LabelLayoutError(`Label Layout is not reachable: ${e.message}`, 0) }
    if (!res.ok) throw new LabelLayoutError((await res.text()) || `Label Layout answered ${res.status}.`, res.status)
    return res
  }
  const name = (n) => `name=${encodeURIComponent(n)}`

  return {
    /** What this plugin is: `{ name, version, api, features, vocabulary: { constants, captionSuffix }, settings: { variableNames } }`. */
    info: async () => (await call('GET', '/v1/info')).json(),
    /** All artwork: `{ items: [{ id, name, layers: [{name, role, on, text}], variableLayers, layerSkus, detectedW, detectedH, ... }] }`. */
    artwork: async () => (await call('GET', '/v1/artwork')).json(),
    /** Adds artwork (a Buffer or Uint8Array of the PDF). The same PDF again returns its existing entry. */
    addArtwork: async (pdf, fileName) => (await call('POST', `/v1/artwork?${name(fileName)}`, { body: pdf, contentType: 'application/pdf' })).json(),
    /** A new version of existing artwork; its SKU names are kept. */
    replaceArtwork: async (id, pdf, fileName) => (await call('PUT', `/v1/artwork/${encodeURIComponent(id)}?${name(fileName)}`, { body: pdf, contentType: 'application/pdf' })).json(),
    /** Which SKU each product layer stands for, where the names differ: `{ 'digestive-fire-220g': 'digestive-fire-212ml' }`. */
    setSkus: async (id, layerToSku) => (await call('PUT', `/v1/artwork/${encodeURIComponent(id)}/skus`, { json: layerToSku })).json(),
    /** Chooses which layers of the artwork are variables (their text is filled in by layer name): `['batch-date', 'batch-ref']`. */
    setVariables: async (id, names) => (await call('PUT', `/v1/artwork/${encodeURIComponent(id)}/variables`, { json: names })).json(),
    /** Plugin-wide settings: `{ variableNames }`, the layer names that new artwork starts with as variables. */
    settings: async () => (await call('GET', '/v1/settings')).json(),
    setSettings: async (settings) => (await call('PUT', '/v1/settings', { json: settings })).json(),
    /** Saved sheet settings: `{ presets: [name], default: name | null }`. Feature `presets`. */
    presets: async () => (await call('GET', '/v1/presets')).json(),
    preset: async (name) => (await call('GET', `/v1/presets/${encodeURIComponent(name)}`)).json(),
    savePreset: async (name, settings) => (await call('PUT', `/v1/presets/${encodeURIComponent(name)}`, { json: settings })).json(),
    deletePreset: async (name) => (await call('DELETE', `/v1/presets/${encodeURIComponent(name)}`)).json(),
    /** The preset the screens start with and jobs without settings use; `null` for the built-in ones. */
    setDefaultPreset: async (name) => (await call('PUT', '/v1/default-preset', { json: { name } })).json(),
    /** Prints a job headless: `{ pdf: Buffer, pages, labels }`. Throws a LabelLayoutError with a sentence for the user when it cannot. */
    print: async (job) => {
      const res = await call('POST', '/v1/print', { json: job })
      return { pdf: Buffer.from(await res.arrayBuffer()), pages: Number(res.headers.get('x-label-layout-pages')), labels: Number(res.headers.get('x-label-layout-labels')) }
    },
    /** Stores a job for the screens. `url` is a one-time link (5 minutes): give it to the signed-in user's browser. */
    openJob: async (job) => (await call('POST', '/v1/jobs', { json: job })).json(),
    /** What a job opened with `openJob` has exported: `{ id, createdAt, exports: [{ id, at, file, pages, labels }] }`. Feature `jobResults`. */
    jobResult: async (id) => (await call('GET', `/v1/jobs/${encodeURIComponent(id)}`)).json(),
    /** One label of a SKU as it prints (a PDF Buffer). Feature `preview`. */
    preview: async (artwork, sku) => Buffer.from(await (await call('GET', `/v1/preview?artwork=${encodeURIComponent(artwork)}&sku=${encodeURIComponent(sku)}`)).arrayBuffer()),
    /** A one-time link that opens the screens without a job. With `{ sku }`, on the library at that SKU's artwork. */
    openScreens: async (opts) => (await call('POST', '/v1/sessions', opts?.sku ? { json: { sku: opts.sku } } : {})).json(),
  }
}
