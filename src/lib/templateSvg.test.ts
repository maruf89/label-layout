// @vitest-environment jsdom
import { describe, expect, it } from 'vitest'
import { defaultSettings } from './settings'
import { labelTemplateSvg, sheetFileName, sheetSvg, templateFileName } from './templateSvg'
import type { Placement, TemplateOption } from './types'

const parse = (svg: string) => {
  const doc = new DOMParser().parseFromString(svg, 'image/svg+xml')
  expect(doc.querySelector('parsererror')).toBeNull() // well-formed XML
  return doc
}
const q = (doc: Document, id: string) => doc.querySelector(`[id="${id}"]`) as Element | null
const attrs = (e: Element | null, ...names: string[]) => names.map((n) => Number(e!.getAttribute(n)))

describe('label template SVG', () => {
  const ws = { top: 2, right: 3, bottom: 4, left: 5 }

  it('is drawn at real size in millimetres', () => {
    const doc = parse(labelTemplateSvg(100, 50, ws, 0))
    const svg = doc.documentElement
    expect(svg.getAttribute('width')).toBe('100mm')
    expect(svg.getAttribute('height')).toBe('50mm')
    expect(svg.getAttribute('viewBox')).toBe('0 0 100 50')
    expect(attrs(q(doc, 'trim')!.querySelector('rect'), 'x', 'y', 'width', 'height')).toEqual([0, 0, 100, 50])
  })

  it('marks the white space border inside the trim, per side', () => {
    const doc = parse(labelTemplateSvg(100, 50, ws, 0))
    // left 5, top 2, so the inner box is 100-5-3 = 92 wide and 50-2-4 = 44 high
    expect(attrs(q(doc, 'whitespace-border'), 'x', 'y', 'width', 'height')).toEqual([5, 2, 92, 44])
    expect(q(doc, 'whitespace-zone')!.getAttribute('fill-rule')).toBe('evenodd')
    expect(doc.documentElement.querySelector('desc')!.textContent).toContain('2 mm top, 3 mm right, 4 mm bottom, 5 mm left')
  })

  it('has separate layers a designer can hide', () => {
    const doc = parse(labelTemplateSvg(100, 50, ws, 1.5))
    for (const id of ['artwork', 'whitespace', 'bleed', 'trim']) expect(q(doc, id), id).not.toBeNull()
    expect(q(doc, 'trim')!.getAttribute('inkscape:label')).toContain('Trim')
  })

  it('grows the artboard by the bleed and keeps the trim at the origin', () => {
    const doc = parse(labelTemplateSvg(100, 50, ws, 1.5))
    expect(doc.documentElement.getAttribute('width')).toBe('103mm')
    expect(doc.documentElement.getAttribute('viewBox')).toBe('-1.5 -1.5 103 53')
    expect(attrs(q(doc, 'bleed')!.querySelector('rect'), 'x', 'y', 'width', 'height')).toEqual([-1.5, -1.5, 103, 53])
  })

  it('leaves out the white space layer when none was requested', () => {
    const doc = parse(labelTemplateSvg(60, 40, { top: 0, right: 0, bottom: 0, left: 0 }, 0))
    expect(q(doc, 'whitespace')).toBeNull()
    expect(q(doc, 'bleed')).toBeNull()
  })

  it('names files by size', () => {
    expect(templateFileName({ width: 99.5, height: 50 })).toBe('label-template-99.5x50mm.svg')
    expect(sheetFileName({ width: 99.5, height: 50, perSheet: 8 })).toBe('sheet-layout-8x-99.5x50mm.svg')
  })
})

describe('sheet SVG', () => {
  const place = (i: number, rotated: boolean): Placement => ({ labelId: 1, copy: i, page: 0, x: 10 + i * 52, y: 10, w: rotated ? 30 : 50, h: rotated ? 50 : 30, rotated, required: true })
  const option = (rotated: boolean): TemplateOption => ({
    cols: 3, rows: 1, perSheet: 3, rotated, width: 50, height: 30, paperUtilization: 10, printableUtilization: 11,
    marginUse: { top: 0, right: 0, bottom: 0, left: 0 }, placements: [0, 1, 2].map((i) => place(i, rotated)),
  })

  it('draws every label of the option, with its white space marker', () => {
    const doc = parse(sheetSvg(option(false), defaultSettings, { top: 1, right: 2, bottom: 1, left: 2 }))
    expect(doc.documentElement.getAttribute('width')).toBe('210mm')
    expect(doc.querySelectorAll('[id^="label-"]').length).toBe(3)
    expect(attrs(q(doc, 'whitespace-border-1'), 'x', 'y', 'width', 'height')).toEqual([12, 11, 46, 28])
  })

  it("turns the white space with a label that is printed turned", () => {
    // label-orientation white space left 4: turned 90° clockwise it faces the top of the page
    const doc = parse(sheetSvg(option(true), defaultSettings, { top: 0, right: 0, bottom: 0, left: 4 }))
    expect(attrs(q(doc, 'whitespace-border-1'), 'x', 'y', 'width', 'height')).toEqual([10, 14, 30, 46])
  })
})
