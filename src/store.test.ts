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
    libraryRemove: vi.fn(async () => {}),
    libraryReplace: vi.fn(async (id: string) => ({
      id, path: '/lib/x.pdf', name: 'x', detectedW: 30, detectedH: 20, pageCount: 1, boxSource: 'MediaBox', warnings: [],
    })),
  },
  errorText: (e: unknown) => String(e),
  inTauri: () => false,
}))
vi.mock('./lib/thumbs', () => ({ forgetThumbnail: () => {}, thumbnail: async () => '' }))

import { api } from './lib/api'
import { useStore } from './store'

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
