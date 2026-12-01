import { describe, expect, it } from 'vitest'
import { defaultSettings } from './settings'
import type { Placement } from './types'
import { clampWhitespace, outlineSegments, overhangFor, rotateCw } from './whitespace'

describe('white space maths (mirrors the Rust engine)', () => {
  it('rotates sides 90° clockwise: left→top, top→right, right→bottom, bottom→left', () => {
    expect(rotateCw({ top: 1, right: 2, bottom: 3, left: 4 })).toEqual({ top: 4, right: 1, bottom: 2, left: 3 })
  })
  it('limits the overhang per side to what the sheet allows', () => {
    expect(overhangFor({ top: 9, right: 1, bottom: 0, left: 2 }, false, { top: 5, right: 5, bottom: 5, left: 1 }))
      .toEqual({ top: 5, right: 1, bottom: 0, left: 1 })
    expect(overhangFor({ top: 9, right: 9, bottom: 9, left: 9 }, false, undefined)).toEqual({ top: 0, right: 0, bottom: 0, left: 0 })
  })
  it('keeps opposite sides within the label', () => {
    expect(clampWhitespace({ top: 2, right: 40, bottom: 100, left: -3 }, 30, 20)).toEqual({ top: 2, right: 30, bottom: 18, left: 0 })
  })
})

describe('outlines in the paper margin', () => {
  const pl = (x: number, y: number): Placement => ({ labelId: 1, copy: 0, page: 0, x, y, w: 100, h: 100, rotated: false, required: true })
  it('leaves out the parts of a label border that lie in the margin (mirrors cuts::outlines)', () => {
    const s = defaultSettings // 5 mm margins
    const segs = outlineSegments([pl(4, 4)], s)
    expect(segs).toHaveLength(2)
    for (const m of segs) for (const [x, y] of [[m.x1, m.y1], [m.x2, m.y2]]) {
      expect(x).toBeGreaterThanOrEqual(5 - 1e-6)
      expect(y).toBeGreaterThanOrEqual(5 - 1e-6)
    }
    expect(outlineSegments([pl(15, 15)], s)).toHaveLength(4)
    expect(outlineSegments([pl(5, 5)], s)).toHaveLength(4)
  })
})
