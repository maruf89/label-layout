import { beforeEach, describe, expect, it, vi } from 'vitest'

// The store talks to Rust through `api`; replace it with a slow fake so calls overlap like they do in the app.
vi.mock('./lib/api', () => ({
  api: {
    inspect: vi.fn(async (paths: string[]) => {
      await new Promise((r) => setTimeout(r, 10))
      return paths.map((p) => ({
        path: p, name: p.split('/').pop()!.replace(/\.pdf$/i, ''), error: null,
        info: { pageCount: 1, widthMm: 60, heightMm: 40, rotation: 0, userUnit: 1, boxSource: 'MediaBox', warnings: [] },
      }))
    }),
    optimize: vi.fn(async () => ({})),
    exportPdf: vi.fn(async () => ({})),
    defaultPreset: vi.fn(async () => null),
    setDefaultPreset: vi.fn(async () => {}),
    loadPreset: vi.fn(async () => ({ spacingX: 7 })),
    loadProject: vi.fn(async () => { throw 'Cannot open.' }),
    libraryRemove: vi.fn(async () => {}),
    libraryUpdate: vi.fn(async (e: unknown) => e),
    libraryReplace: vi.fn(async (id: string) => ({
      id, path: '/lib/x.pdf', name: 'x', detectedW: 30, detectedH: 20, pageCount: 1, boxSource: 'MediaBox', warnings: [],
    })),
  },
  errorText: (e: unknown) => String(e),
  inTauri: () => false,
}))
vi.mock('./lib/thumbs', () => ({ forgetThumbnail: () => {}, thumbnail: async () => '' }))

import { api } from './lib/api'
import { labelView, toInput, useStore } from './store'

const paths = () => useStore.getState().labels.map((l) => l.path)
const ids = () => useStore.getState().labels.map((l) => l.id)

beforeEach(() => {
  useStore.getState().newProject()
  vi.mocked(api.inspect).mockClear()
})

describe('importing PDFs', () => {
  it('a PDF dropped twice at once becomes one label (two drop listeners, or a double drop)', async () => {
    const { addPaths } = useStore.getState()
    await Promise.all([addPaths(['/a/one.pdf']), addPaths(['/a/one.pdf'])])
    expect(paths()).toEqual(['/a/one.pdf'])
  })

  it('a PDF that is already in the job is not added again', async () => {
    const { addPaths } = useStore.getState()
    await addPaths(['/a/one.pdf'])
    await addPaths(['/a/one.pdf'])
    expect(paths()).toEqual(['/a/one.pdf'])
  })

  it('the same path twice in one drop is added once', async () => {
    await useStore.getState().addPaths(['/a/one.pdf', '/a/one.pdf'])
    expect(paths()).toEqual(['/a/one.pdf'])
  })

  it('overlapping drops of different files keep every file and give unique ids', async () => {
    const { addPaths } = useStore.getState()
    await Promise.all([addPaths(['/a/one.pdf', '/a/two.pdf']), addPaths(['/a/two.pdf', '/a/three.pdf'])])
    expect([...paths()].sort()).toEqual(['/a/one.pdf', '/a/three.pdf', '/a/two.pdf'])
    expect(new Set(ids()).size).toBe(3)
  })

  it('a file can be added again after it was removed', async () => {
    const { addPaths } = useStore.getState()
    await addPaths(['/a/one.pdf'])
    useStore.getState().removeLabel(ids()[0])
    await addPaths(['/a/one.pdf'])
    expect(paths()).toEqual(['/a/one.pdf'])
  })

  it('ignores files that are not PDFs', async () => {
    await useStore.getState().addPaths(['/a/notes.txt'])
    expect(paths()).toEqual([])
    expect(api.inspect).not.toHaveBeenCalled()
  })
})

describe('library entries used by the job', () => {
  const entry = { id: 'e1', path: '/lib/x.pdf', name: 'x', detectedW: 60, detectedH: 40 } as never
  const addLinked = () => {
    useStore.setState({ library: [{ ...(entry as object), overrideW: null, overrideH: null, quantity: 1, canRotate: true, required: true, maxExtra: 0, whitespace: { top: 0, right: 0, bottom: 0, left: 0 }, pageCount: 1, boxSource: 'MediaBox', warnings: [], missing: false }] as never })
    useStore.getState().addFromLibrary(['e1'])
  }

  it('cannot be deleted while a job label uses its PDF', async () => {
    addLinked()
    await useStore.getState().libraryRemove(['e1'])
    expect(api.libraryRemove).not.toHaveBeenCalled()
    expect(useStore.getState().notice?.kind).toBe('error')
  })

  it('replacing the PDF updates the size of the job labels that use it', async () => {
    addLinked()
    await useStore.getState().libraryReplace('e1', '/new.pdf')
    const l = useStore.getState().labels[0]
    expect([l.detectedW, l.detectedH]).toEqual([30, 20])
  })
})

describe('layered artwork', () => {
  const layers = [
    { name: 'visible', role: 'visible', on: true, text: '' },
    { name: 'sku-a', role: 'product', on: false, text: '' },
    { name: 'batch-date', role: 'variable', on: false, text: '00/00/0000' },
  ]

  it('the same PDF can be added again for another product, and only filled variables are sent', async () => {
    await useStore.getState().addPaths(['/a/honey.pdf'])
    const id = ids()[0]
    useStore.getState().updateLabel(id, { layers, layer: 'sku-a', variables: { 'batch-date': '01/12/2027', 'batch-ref': '  ' } })
    useStore.getState().duplicateLabel(id)
    const [first, copy] = useStore.getState().labels
    expect(copy.id).not.toBe(first.id)
    expect([copy.path, copy.layer, copy.variables]).toEqual([first.path, 'sku-a', { 'batch-date': '01/12/2027', 'batch-ref': '  ' }])
    expect(toInput(first)).toMatchObject({ layer: 'sku-a', texts: { 'batch-date': '01/12/2027' } })
    expect(Object.keys(toInput(first).texts ?? {})).toEqual(['batch-date'])
    expect(labelView(first)).toEqual({ layer: 'sku-a', texts: { 'batch-date': '01/12/2027' }, variableLayers: ['batch-date'] })
    useStore.getState().updateLabel(copy.id, { variables: { 'batch-date': '02/12/2027' } })
    expect(useStore.getState().labels[0].variables['batch-date']).toBe('01/12/2027')
  })

  it('choosing a layer as a variable updates the roles at once, and only a layer with text can be one', () => {
    const entry = (id: string) => ({ id, name: 'Honey', path: '/lib/h.pdf', layers: [...layers, { name: 'batch-date-label', role: 'product', on: false, text: '' }], variableLayers: ['batch-date'] })
    useStore.setState({ library: [entry('e1')] as never })
    const role = (n: string) => useStore.getState().library[0].layers!.find((l) => l.name === n)!.role
    expect([role('batch-date'), role('batch-date-label')]).toEqual(['variable', 'product']) // as stored; the caption follows the next update
    useStore.getState().libraryUpdate('e1', { variableLayers: ['batch-date', 'sku-a', 'visible'] }) // sku-a has no text, visible is reserved
    expect(useStore.getState().library[0].variableLayers).toEqual(['batch-date'])
    expect([role('batch-date'), role('batch-date-label'), role('sku-a'), role('visible')]).toEqual(['variable', 'caption', 'product', 'visible'])
    useStore.getState().libraryUpdate('e1', { variableLayers: [] })
    expect([role('batch-date'), role('batch-date-label')]).toEqual(['product', 'product'])
    vi.mocked(api.libraryUpdate).mockClear()
  })

  it('a label sends the layers its artwork chose as variables, so a variable nobody filled stays hidden', async () => {
    await useStore.getState().addPaths(['/a/honey2.pdf'])
    useStore.getState().updateLabel(ids()[0], { layers, layer: null, variables: {} })
    expect(toInput(useStore.getState().labels[0]).variableLayers).toEqual(['batch-date'])
  })

  it('an untouched PDF previews as saved', async () => {
    await useStore.getState().addPaths(['/a/plain.pdf'])
    expect(labelView(useStore.getState().labels[0])).toBeUndefined()
  })

  it('a job loaded from another program replaces the job and lays it out', async () => {
    vi.mocked(api.optimize).mockResolvedValue({ pages: 1, placements: [] } as never)
    const item = { id: 'e1', path: '/lib/h.pdf', name: 'Honey', detectedW: 60, detectedH: 40, layers, layerSkus: {}, whitespace: { top: 0, right: 0, bottom: 0, left: 0 } }
    useStore.getState().loadJob({ id: 'j1', labels: [{ item: item as never, layer: 'sku-a', variables: { 'batch-date': '01/12/2027' }, quantity: 6, name: 'Honey · sku-a', optional: false, maxExtra: 0 }], settings: { ...useStore.getState().settings, bleed: 1.5 } })
    const [l] = useStore.getState().labels
    expect([l.quantity, l.layer, l.libraryId, l.name]).toEqual([6, 'sku-a', 'e1', 'Honey · sku-a'])
    expect(useStore.getState().settings.bleed).toBe(1.5)
    await vi.waitFor(() => expect(api.optimize).toHaveBeenCalled())
    expect(vi.mocked(api.optimize).mock.calls[0][0][0]).toMatchObject({ layer: 'sku-a', texts: { 'batch-date': '01/12/2027' }, quantity: 6 })
  })
})

describe('a job from another program', () => {
  it('its own filler choices win over the library entry\'s defaults', () => {
    vi.mocked(api.optimize).mockResolvedValue({ pages: 1, placements: [] } as never)
    const item = { id: 'e1', path: '/lib/h.pdf', name: 'H', detectedW: 60, detectedH: 40, required: false, maxExtra: 9 } as never
    const label = { item, layer: null, variables: {}, quantity: 3, name: 'H' }
    useStore.getState().loadJob({ id: 'j1', labels: [{ ...label, optional: false, maxExtra: 2 }, { ...label, optional: true, maxExtra: 0 }], settings: useStore.getState().settings })
    expect(useStore.getState().labels.map((l) => [l.required, l.maxExtra])).toEqual([[true, 2], [false, 0]])
  })
})

describe('exports are tied to the job the screens opened for', () => {
  it('sends the job id, until a new project is started', async () => {
    vi.mocked(api.optimize).mockResolvedValue({ pages: 1, placements: [] } as never)
    useStore.getState().loadJob({ id: 'j7', labels: [], settings: useStore.getState().settings })
    useStore.setState({ layout: { pages: 1, placements: [] } as never })
    await useStore.getState().exportPdf('/x.pdf', false)
    expect(vi.mocked(api.exportPdf).mock.calls[0][1]).toBe('j7')
    useStore.getState().newProject()
    expect(useStore.getState().jobId).toBeNull()
  })
})

describe('the default preset', () => {
  it('is set by loading a preset, and is what a new project and the next start use', async () => {
    await useStore.getState().loadPreset('Wide')
    expect(api.setDefaultPreset).toHaveBeenCalledWith('Wide')
    useStore.getState().resetSettings()
    useStore.getState().newProject()
    expect(useStore.getState().settings.spacingX).toBe(7)
    useStore.getState().resetSettings()
    vi.mocked(api.defaultPreset).mockResolvedValueOnce({ name: 'Wide', settings: { spacingX: 9 } } as never)
    await useStore.getState().applyDefaultPreset()
    expect(useStore.getState().settings.spacingX).toBe(9)
  })

  it('does not replace the settings of a job that arrived first', async () => {
    useStore.getState().resetSettings()
    vi.mocked(api.defaultPreset).mockImplementationOnce(async () => {
      useStore.setState((s) => ({ settings: { ...s.settings, spacingX: 3 } }))
      return { name: 'Wide', settings: { spacingX: 9 } } as never
    })
    await useStore.getState().applyDefaultPreset()
    expect(useStore.getState().settings.spacingX).toBe(3)
  })
})
