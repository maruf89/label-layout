// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

vi.mock('../lib/api', () => ({
  api: { exportPdf: vi.fn(async (r: { outputPath: string }) => ({ path: r.outputPath, pages: 1, placements: 1, checks: [], warnings: [] })), writePng: vi.fn(), readPdf: vi.fn(async () => new ArrayBuffer(1)) },
  errorText: (e: unknown) => String(e),
  inTauri: () => false,
}))
vi.mock('../lib/thumbs', () => ({ forgetThumbnail: () => {}, thumbnail: async () => '' }))
vi.mock('../lib/jpg', () => ({ pdfToJpgs: vi.fn(async (_d: ArrayBuffer, pages: number, save: (b: Uint8Array, n: number) => Promise<void>) => { for (let n = 1; n <= pages; n++) await save(new Uint8Array(1), n) }) }))
vi.mock('@tauri-apps/plugin-dialog', () => ({ save: vi.fn(), open: vi.fn(), ask: vi.fn() }))
vi.mock('@tauri-apps/api/path', () => ({ downloadDir: vi.fn(async () => '/Users/me/Downloads') }))

import { api } from '../lib/api'
import { useStore } from '../store'
import ExportDialog from './ExportDialog'

const layout = { pages: 1, placements: [], marks: [], stats: {}, usable: { x: 0, y: 0, w: 1, h: 1 } } as never
const exported = () => vi.mocked(api.exportPdf).mock.calls.map((c) => c[0].outputPath)

const memory = new Map<string, string>()
vi.stubGlobal('localStorage', {
  getItem: (k: string) => memory.get(k) ?? null, setItem: (k: string, v: string) => void memory.set(k, v),
  removeItem: (k: string) => void memory.delete(k), clear: () => memory.clear(),
})

beforeEach(() => {
  memory.clear()
  vi.mocked(api.exportPdf).mockClear()
  useStore.getState().newProject()
  useStore.setState({ layout })
})
afterEach(cleanup)

async function exportAs(name: string) {
  render(<ExportDialog onClose={() => {}} />)
  const input = screen.getByLabelText('File name') as HTMLInputElement
  await waitFor(() => expect((screen.getByDisplayValue(/Downloads|\//) as HTMLInputElement).value).not.toBe(''))
  fireEvent.change(input, { target: { value: name } })
  fireEvent.click(screen.getByText('Export'))
  await screen.findByText(/Exported and verified/)
  cleanup()
}

describe('export dialog', () => {
  it('shows .pdf as a fixed suffix and never doubles it', async () => {
    render(<ExportDialog onClose={() => {}} />)
    expect(screen.getByText('.pdf')).toBeTruthy()
    const input = screen.getByLabelText('File name') as HTMLInputElement
    fireEvent.change(input, { target: { value: 'job.pdf' } })
    expect(input.value).toBe('job')
    fireEvent.change(input, { target: { value: 'a/b\\c' } })
    expect(input.value).toBe('abc')
  })

  it('offers the folder and name of the last export instead of labels.pdf', async () => {
    await exportAs('Spring run')
    expect(exported()).toEqual(['/Users/me/Downloads/Spring run.pdf'])
    render(<ExportDialog onClose={() => {}} />)
    expect((screen.getByLabelText('File name') as HTMLInputElement).value).toBe('Spring run')
    expect(screen.getByDisplayValue('/Users/me/Downloads')).toBeTruthy()
    fireEvent.click(screen.getByText('Export'))
    await screen.findByText(/Exported and verified/)
    expect(exported()[1]).toBe('/Users/me/Downloads/Spring run.pdf')
  })

  it('remembers separately for each project', async () => {
    useStore.setState({ projectPath: '/p/one.labellayout' })
    await exportAs('one-out')
    useStore.setState({ projectPath: '/p/two.labellayout' })
    render(<ExportDialog onClose={() => {}} />)
    expect((screen.getByLabelText('File name') as HTMLInputElement).value).toBe('two')
    cleanup()
    useStore.setState({ projectPath: '/p/one.labellayout' })
    render(<ExportDialog onClose={() => {}} />)
    expect((screen.getByLabelText('File name') as HTMLInputElement).value).toBe('one-out')
  })

  it('writes a JPG per sheet from the exported PDF when asked', async () => {
    render(<ExportDialog onClose={() => {}} />)
    await screen.findByDisplayValue('/Users/me/Downloads')
    fireEvent.click(screen.getByText('Also save a 300 dpi JPG of each sheet'))
    fireEvent.click(screen.getByText('Export'))
    await screen.findByText(/JPG: .*labels-sheet-1\.jpg/)
    expect(vi.mocked(api.readPdf)).toHaveBeenCalledWith('/Users/me/Downloads/labels.pdf')
  })
})
