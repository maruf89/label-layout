import type { Settings } from './types'

export const defaultSettings: Settings = {
  sheet: {
    width: 210,
    height: 297,
    margins: { top: 5, right: 5, bottom: 5, left: 5 },
    printerMargins: { top: 4, right: 4, bottom: 4, left: 4 },
    respectPrinterArea: false,
  },
  spacingX: 2,
  spacingY: 2,
  minDistance: 0,
  allowRotation: true,
  effort: 'balanced',
  preferPracticalCutting: true,
  preferGrouping: true,
  allowMixedPages: true,
  cut: { mode: 'none', thickness: 0.15, color: '#000000', markLength: 3, markOffset: 1, outline: false, hideInMargins: false },
  bleed: 0,
  fillLeftover: true,
  autoFill: false,
}

/** Fills in fields a saved preset or project may predate. */
export const withDefaults = (s: Partial<Settings>): Settings => ({
  ...defaultSettings, ...s,
  sheet: { ...defaultSettings.sheet, ...s.sheet },
  cut: { ...defaultSettings.cut, ...s.cut },
})
