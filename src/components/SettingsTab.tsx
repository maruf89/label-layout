import type { Margins, Settings } from '../lib/types'
import { useStore } from '../store'
import { Button, NumField, Row, Section, Segmented, Toggle } from './ui'

const PAPERS: Record<string, [number, number]> = {
  A3: [297, 420], A4: [210, 297], A5: [148, 210], Letter: [215.9, 279.4], Legal: [215.9, 355.6],
}

const near = (a: number, b: number) => Math.abs(a - b) < 0.05

function presetOf(w: number, h: number): string {
  const [s, l] = [Math.min(w, h), Math.max(w, h)]
  return Object.entries(PAPERS).find(([, [pw, ph]]) => near(pw, s) && near(ph, l))?.[0] ?? 'Custom'
}

function MarginGrid({ value, onChange }: { value: Margins; onChange: (m: Margins) => void }) {
  const sides: (keyof Margins)[] = ['top', 'right', 'bottom', 'left']
  return (
    <div className="grid grid-cols-4 gap-2">
      {sides.map((k) => (
        <label key={k} className="text-xs capitalize text-slate-500">
          {k}
          <NumField className="mt-1" value={value[k]} min={0} unit="mm" onChange={(n) => onChange({ ...value, [k]: n })} />
        </label>
      ))}
    </div>
  )
}

export default function SettingsTab() {
  const { settings: s, setSettings, resetSettings } = useStore()
  const set = (patch: Partial<Settings>) => setSettings((cur) => ({ ...cur, ...patch }))
  const setSheet = (patch: Partial<Settings['sheet']>) => setSettings((cur) => ({ ...cur, sheet: { ...cur.sheet, ...patch } }))

  const landscape = s.sheet.width > s.sheet.height
  const preset = presetOf(s.sheet.width, s.sheet.height)

  const choosePreset = (name: string) => {
    if (name === 'Custom') return
    const [w, h] = PAPERS[name]
    setSheet(landscape ? { width: h, height: w } : { width: w, height: h })
  }
  const setOrientation = (o: 'portrait' | 'landscape') => {
    const [lo, hi] = [Math.min(s.sheet.width, s.sheet.height), Math.max(s.sheet.width, s.sheet.height)]
    setSheet(o === 'landscape' ? { width: hi, height: lo } : { width: lo, height: hi })
  }

  return (
    <div className="mx-auto max-w-5xl space-y-5 p-6">
      <div className="flex items-center justify-between">
        <h2 className="text-lg font-semibold text-slate-900">Settings</h2>
        <Button onClick={resetSettings}>Restore defaults</Button>
      </div>

      <div className="grid gap-5 lg:grid-cols-2">
        <Section title="Paper">
          <Row label="Format">
            <select value={preset} onChange={(e) => choosePreset(e.target.value)} className="rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm">
              {[...Object.keys(PAPERS), 'Custom'].map((p) => <option key={p}>{p}</option>)}
            </select>
          </Row>
          <Row label="Size">
            <div className="flex items-center gap-1.5">
              <NumField className="w-24" value={s.sheet.width} min={10} unit="mm" onChange={(n) => setSheet({ width: n })} />
              <span className="text-slate-400">×</span>
              <NumField className="w-24" value={s.sheet.height} min={10} unit="mm" onChange={(n) => setSheet({ height: n })} />
            </div>
          </Row>
          <Row label="Orientation">
            <Segmented value={landscape ? 'landscape' : 'portrait'} onChange={setOrientation}
              options={[{ value: 'portrait', label: 'Portrait' }, { value: 'landscape', label: 'Landscape' }]} />
          </Row>
        </Section>

        <Section title="Margins" hint="Space kept clear around the edge of the sheet.">
          <MarginGrid value={s.sheet.margins} onChange={(margins) => setSheet({ margins })} />
          <div className="border-t border-slate-100 pt-3">
            <Toggle checked={s.sheet.respectPrinterArea} onChange={(b) => setSheet({ respectPrinterArea: b })}
              label="Respect my printer's non-printable area" hint="The larger of the two margins is used on each side." />
            {s.sheet.respectPrinterArea && (
              <div className="mt-3">
                <div className="mb-1 text-xs font-medium text-slate-500">Printer non-printable margins</div>
                <MarginGrid value={s.sheet.printerMargins} onChange={(printerMargins) => setSheet({ printerMargins })} />
              </div>
            )}
          </div>
        </Section>

        <Section title="Spacing" hint="Minimum gap between neighbouring labels.">
          <Row label="Horizontal"><NumField className="w-28" value={s.spacingX} min={0} unit="mm" onChange={(n) => set({ spacingX: n })} /></Row>
          <Row label="Vertical"><NumField className="w-28" value={s.spacingY} min={0} unit="mm" onChange={(n) => set({ spacingY: n })} /></Row>
          <Row label="Minimum distance (both axes)"><NumField className="w-28" value={s.minDistance} min={0} unit="mm" onChange={(n) => set({ minDistance: n })} /></Row>
        </Section>

        <Section title="Optimization">
          <Row label="Effort">
            <Segmented value={s.effort} onChange={(effort) => set({ effort })}
              options={[{ value: 'fast', label: 'Fast' }, { value: 'balanced', label: 'Balanced' }, { value: 'thorough', label: 'Thorough' }]} />
          </Row>
          <Toggle checked={s.allowRotation} onChange={(b) => set({ allowRotation: b })} label="Allow 90° rotation" hint="Labels are turned, never scaled. Per-label locks still apply." />
          <Toggle checked={s.preferPracticalCutting} onChange={(b) => set({ preferPracticalCutting: b })} label="Prefer practical cutting" hint="When sheet counts tie, choose row layouts you can cut with straight edge-to-edge cuts." />
          <Toggle checked={s.preferGrouping} onChange={(b) => set({ preferGrouping: b })} label="Keep identical labels together" hint="Only as a tie-breaker; fewer sheets always wins." />
          <Toggle checked={s.allowMixedPages} onChange={(b) => set({ allowMixedPages: b })} label="Allow mixed label types on one sheet" />
        </Section>
      </div>

      <p className="text-xs text-slate-500">Cutting marks, bleed, saved presets and project files arrive in the next phase.</p>
    </div>
  )
}
