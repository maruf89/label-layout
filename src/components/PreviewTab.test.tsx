// @vitest-environment jsdom
import { act, cleanup, render, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Mark, Settings } from '../lib/types'

// The engine stand-in: crop marks only reach into the margin while they are not hidden.
const markFor = (s: Settings): Mark[] => (s.cut.hideInMargins ? [{ page: 0, x1: 5, y1: 20, x2: 40, y2: 20 }] : [{ page: 0, x1: 0, y1: 20, x2: 40, y2: 20 }])
vi.mock('../lib/api', () => ({
  api: { checkLayout: vi.fn(async (_l: unknown, s: Settings) => ({ violations: [], marks: markFor(s), stats: {}, pages: 1 })) },
  errorText: (e: unknown) => String(e),
  inTauri: () => false,
}))
vi.mock('../lib/thumbs', () => ({ forgetThumbnail: () => {}, thumbnail: async () => '' }))
vi.mock('@tauri-apps/plugin-dialog', () => ({ save: vi.fn(), open: vi.fn(), ask: vi.fn() }))

import { api } from '../lib/api'
import { useStore } from '../store'
import PreviewTab from './PreviewTab'

vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} unobserve() {} })

const placement = { labelId: 1, copy: 0, page: 0, x: 3, y: 3, w: 50, h: 30, rotated: false, required: true }
const stats = { totalRequired: 1, placedRequired: 1, placedExtra: 0, rotatedCount: 0, usableAreaPerPage: 1, overallUtilization: 1,
  perPage: [{ page: 0, counts: [], labelArea: 1, utilization: 1, paperUtilization: 1, remainingArea: 1 }] }

beforeEach(() => {
  vi.mocked(api.checkLayout).mockClear()
  useStore.getState().newProject()
  const s = useStore.getState().settings
  useStore.setState({
    settings: { ...s, cut: { ...s.cut, mode: 'cropMarks', hideInMargins: false } },
    labels: [{ id: 1, path: '/a.pdf', name: 'A', detectedW: 50, detectedH: 30, overrideW: null, overrideH: null, quantity: 1, canRotate: true,
      required: true, maxExtra: 0, pageCount: 1, boxSource: 'MediaBox', warnings: [], whitespace: { top: 2, right: 2, bottom: 2, left: 2 }, layers: [], layer: null, variables: {} } as never],
    layout: {
      // made by an earlier Optimize, when marks were not hidden
      marks: [{ page: 0, x1: 0, y1: 20, x2: 40, y2: 20 }], usable: { x: 5, y: 5, w: 200, h: 287 }, gapX: 2, gapY: 2, pages: 1,
      placements: [placement], unplaced: [], stats, strategy: '', candidates: [], warnings: [],
    } as never,
  })
})
afterEach(cleanup)

const lineXs = (c: HTMLElement) => [...c.querySelectorAll('line')].map((l) => Number(l.getAttribute('x1')))

describe('preview cut lines', () => {
  it('redraws the cut lines when the settings change, without a new Optimize', async () => {
    const { container } = render(<PreviewTab />)
    await waitFor(() => expect(api.checkLayout).toHaveBeenCalled())
    expect(lineXs(container)).toContain(0)
    act(() => useStore.getState().setSettings((s) => ({ ...s, cut: { ...s.cut, hideInMargins: true } })))
    await waitFor(() => expect(lineXs(container)).toEqual([5]))
  })

  it('clips artwork and lines to the printable area while margins are hidden', async () => {
    act(() => useStore.getState().setSettings((s) => ({ ...s, cut: { ...s.cut, hideInMargins: true } })))
    const { container } = render(<PreviewTab />)
    await waitFor(() => expect(lineXs(container)).toEqual([5]))
    const rect = container.querySelector('#printable rect')!
    expect([rect.getAttribute('x'), rect.getAttribute('y'), rect.getAttribute('width'), rect.getAttribute('height')]).toEqual(['5', '5', '200', '287'])
    expect(container.querySelector('line')!.closest('g[clip-path="url(#printable)"]')).toBeTruthy()
  })
})
