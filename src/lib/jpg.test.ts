import { describe, expect, it, vi } from 'vitest'

vi.mock('pdfjs-dist/legacy/build/pdf.mjs', () => ({ GlobalWorkerOptions: {} }))
vi.mock('pdfjs-dist/legacy/build/pdf.worker.min.mjs?url', () => ({ default: '' }))

import { setJpegDpi } from './jpg'

describe('setJpegDpi', () => {
  // SOI, APP0 "JFIF" 1.01, units 0, density 1x1: what a canvas writes
  const jfif = () => new Uint8Array([0xff, 0xd8, 0xff, 0xe0, 0, 16, 0x4a, 0x46, 0x49, 0x46, 0, 1, 1, 0, 0, 1, 0, 1, 0, 0])

  it('records dots per inch so the sheet prints at real size', () => {
    expect([...setJpegDpi(jfif(), 300).slice(13, 18)]).toEqual([1, 1, 44, 1, 44])
  })

  it('refuses data it cannot stamp', () => {
    expect(() => setJpegDpi(new Uint8Array([0xff, 0xd8, 0xff, 0xdb]), 300)).toThrow()
  })
})
