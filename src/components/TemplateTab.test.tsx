// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const option = (w: number, h: number, cols: number, rows: number) => ({
  cols, rows, perSheet: cols * rows, rotated: false, width: w, height: h, paperUtilization: 60, printableUtilization: 64,
  marginUse: { top: 0, right: 0, bottom: 0, left: 1 },
  placements: Array.from({ length: cols * rows }, (_, i) => ({ labelId: 1, copy: i, page: 0, x: 5 + (i % cols) * (w + 2), y: 5 + Math.floor(i / cols) * (h + 2), w, h, rotated: false, required: true })),
})
const report = { options: [option(100, 50, 2, 5), option(60, 40, 3, 7)], plainBestCount: 8, plainBestUtilization: 50, warnings: [] }

vi.mock('../lib/api', () => ({
  api: { recommendTemplates: vi.fn(async () => report), writeSvg: vi.fn(async () => {}) },
  errorText: (e: unknown) => String(e),
  inTauri: () => false,
}))
vi.mock('../lib/thumbs', () => ({ forgetThumbnail: () => {}, thumbnail: async () => '' }))
vi.mock('@tauri-apps/plugin-dialog', () => ({ save: vi.fn(async () => '/tmp/out.svg'), open: vi.fn(), ask: vi.fn() }))

import { save } from '@tauri-apps/plugin-dialog'
import { api } from '../lib/api'
import { useStore } from '../store'
import TemplateTab from './TemplateTab'

beforeEach(() => { vi.mocked(api.recommendTemplates).mockClear(); vi.mocked(api.writeSvg).mockClear(); useStore.getState().newProject() })
afterEach(cleanup)

describe('template maker', () => {
  it('asks the engine for options with the entered ranges and shows them', async () => {
    render(<TemplateTab />)
    expect(await screen.findByText('100 × 50 mm', { selector: '.text-sm' })).toBeTruthy()
    const [settings, request] = vi.mocked(api.recommendTemplates).mock.calls[0]
    expect(request).toMatchObject({ minW: 40, maxW: 100, minH: 30, maxH: 100, whitespace: { top: 2, right: 2, bottom: 2, left: 2 } })
    expect(settings.sheet.width).toBe(210)
    expect(screen.getByText(/\+13 per sheet/)).toBeTruthy() // best is 21 labels (3 x 7) against 8 without white space
  })

  it('downloads the selected template as an .svg through the save dialog', async () => {
    render(<TemplateTab />)
    await screen.findByText('100 × 50 mm', { selector: '.text-sm' })
    fireEvent.click(screen.getByText('Download label template (.svg)'))
    await waitFor(() => expect(api.writeSvg).toHaveBeenCalledTimes(1))
    expect(vi.mocked(save).mock.calls[0][0]).toMatchObject({ defaultPath: 'label-template-100x50mm.svg' })
    const [path, svg] = vi.mocked(api.writeSvg).mock.calls[0]
    expect(path).toBe('/tmp/out.svg')
    expect(svg).toContain('width="100mm"')
    expect(svg).toContain('id="whitespace-border"') // the white space marker is in the file
  })

  it('downloads the option you clicked, not the first one', async () => {
    render(<TemplateTab />)
    fireEvent.click(await screen.findByText('60 × 40 mm', { selector: '.text-sm' }))
    fireEvent.click(screen.getByText('Download label template (.svg)'))
    await waitFor(() => expect(api.writeSvg).toHaveBeenCalled())
    expect(vi.mocked(api.writeSvg).mock.calls[0][1]).toContain('width="60mm"')
  })

  it('does not call the engine while the range is impossible', async () => {
    useStore.getState().setTemplate({ minW: 90, maxW: 50 })
    render(<TemplateTab />)
    expect(await screen.findByText('The smallest size cannot be larger than the largest size.', { selector: 'p' })).toBeTruthy()
    await new Promise((r) => setTimeout(r, 400))
    expect(api.recommendTemplates).not.toHaveBeenCalled()
  })

  it('sends the locked ratio to the engine, and nothing when it is unlocked', async () => {
    const last = () => { const c = vi.mocked(api.recommendTemplates).mock.calls; return c[c.length - 1][1] }
    render(<TemplateTab />)
    useStore.getState().setTemplate({ minW: 40, maxW: 100, minH: 30, maxH: 100, ratio: null })
    await waitFor(() => expect(api.recommendTemplates).toHaveBeenCalled())
    expect(vi.mocked(api.recommendTemplates).mock.calls[0][1].ratio ?? null).toBeNull()
    fireEvent.click(screen.getByLabelText(/Lock ratio/))
    await waitFor(() => expect(last().ratio).toBe(1.5))
    fireEvent.click(screen.getByText('2:1'))
    await waitFor(() => expect(last().ratio).toBe(2))
    fireEvent.click(screen.getByLabelText(/Lock ratio/))
    await waitFor(() => expect(last().ratio ?? null).toBeNull())
  })
})
