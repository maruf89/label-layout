import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

const layers = [{ name: 'visible', role: 'visible', on: true, text: '' }, { name: 'layer-a', role: 'product', on: false, text: '' }]
const entry = (id: string, name: string, layerSkus: Record<string, string> = {}) => ({
  id, name, path: `/lib/${id}.pdf`, detectedW: 60, detectedH: 40, overrideW: null, overrideH: null, tags: [], notes: '', warnings: [],
  whitespace: { top: 0, right: 0, bottom: 0, left: 0 }, quantity: 1, maxExtra: 0, required: true, canRotate: true, missing: false,
  boxSource: 'MediaBox', pageCount: 1, addedAt: 0, layers, layerSkus, variableLayers: [],
})

vi.mock('../lib/api', () => ({
  api: {
    libraryList: vi.fn(async () => ({ items: [entry('e1', 'Other', { 'layer-a': 'sku-held' })], warnings: [] })),
    librarySettings: vi.fn(async () => ({ variableNames: [] })),
    libraryAdd: vi.fn(async () => ({ added: [], skipped: ['already there'], existing: [entry('e2', 'Honey')] })),
    libraryUpdate: vi.fn(async (e: unknown) => e),
  },
  errorText: (e: unknown) => String(e),
  inTauri: () => false,
}))
vi.mock('../lib/thumbs', () => ({ thumbnail: async () => '', forgetThumbnail: () => {} }))
vi.mock('../lib/filedrop', () => ({ useFileDrop: () => {} }))
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), ask: vi.fn() }))

import { useStore } from '../store'
import LibraryTab from './LibraryTab'

afterEach(() => { cleanup(); useStore.setState({ skuRequest: null, library: [], libraryLoaded: false }) })

describe('opened for a SKU', () => {
  it('selects the artwork that holds it and asks for nothing', async () => {
    await useStore.getState().openSku('sku-held')
    expect(useStore.getState().tab).toBe('library')
    render(<LibraryTab />)
    await screen.findByText('Label details')
    expect(screen.queryByText('Add artwork for sku-held')).toBeNull()
  })

  it('asks for artwork, then connects a product layer of the upload to the SKU', async () => {
    await useStore.getState().openSku('sku-new')
    useStore.setState((s) => ({ library: [...s.library, entry('e2', 'Honey') as never] }))
    render(<LibraryTab />)
    await screen.findByText('Add artwork for sku-new')
    expect(screen.queryByText('Label details')).toBeNull()
    // the file was already in the library: it is still the one to connect
    await useStore.getState().libraryAdd(['/a/honey.pdf'])
    fireEvent.change(await screen.findByLabelText('Layer for sku-new'), { target: { value: 'layer-a' } })
    fireEvent.click(screen.getByText('Connect'))
    await waitFor(() => expect(screen.queryByText('Add artwork for sku-new')).toBeNull())
    expect(useStore.getState().library.find((i) => i.id === 'e2')!.layerSkus).toEqual({ 'layer-a': 'sku-new' })
  })
})
