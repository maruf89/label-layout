import { useEffect, useState } from 'react'
import type { CutMode, Margins, Settings } from '../lib/types'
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

function Presets() {
  const { presets, refreshPresets, savePreset, loadPreset, deletePreset, defaultPreset, clearDefaultPreset } = useStore()
  const [chosen, setChosen] = useState('')
  const [name, setName] = useState('')
  useEffect(() => { void refreshPresets() }, [refreshPresets])
  useEffect(() => { if (chosen && !presets.includes(chosen)) setChosen('') }, [presets, chosen])
  return (
    <Section title="Presets" hint="Save the current settings under a name. The preset you load stays in use: the app starts with it next time.">
      <div className="flex flex-wrap items-center gap-2">
        <select value={chosen} onChange={(e) => setChosen(e.target.value)} className="min-w-[200px] rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm">
          <option value="">{presets.length ? 'Choose a preset…' : 'No presets saved yet'}</option>
          {presets.map((p) => <option key={p}>{p}</option>)}
        </select>
        <Button onClick={() => void loadPreset(chosen)} disabled={!chosen}>Load</Button>
        <Button variant="danger" onClick={() => void deletePreset(chosen)} disabled={!chosen} title="Delete preset">✕</Button>
        <div className="mx-2 h-5 w-px bg-slate-200" />
        <input value={name} onChange={(e) => setName(e.target.value)} placeholder="Preset name"
          onKeyDown={(e) => { if (e.key === 'Enter' && name.trim()) { void savePreset(name); setName('') } }}
          className="w-44 rounded-md border border-slate-300 px-2 py-1.5 text-sm" />
        <Button onClick={() => { void savePreset(name); setName('') }} disabled={!name.trim()}>Save current settings</Button>
      </div>
      {defaultPreset && (
        <div className="mt-2 flex items-center gap-2 text-sm text-slate-600">
          <span>Starts with “{defaultPreset}”.</span>
          <Button variant="ghost" onClick={() => void clearDefaultPreset()}>Use built-in settings instead</Button>
        </div>
      )}
    </Section>
  )
}

const CUT_MODES: { value: CutMode; label: string }[] = [
  { value: 'none', label: 'None' },
  { value: 'separators', label: 'Separators' },
  { value: 'cropMarks', label: 'Crop marks' },
  { value: 'fullLines', label: 'Full cut lines' },
]
const CUT_HINT: Record<CutMode, string> = {
  none: 'No marks are printed.',
  separators: 'A thin line in the middle of the gap between neighbouring labels.',
  cropMarks: 'Four small ticks around each label, outside its edge (and bleed). Needs wider gaps and margins; they grow automatically.',
  fullLines: 'Straight lines from edge to edge of the sheet, through the gaps. Only possible when the sheet can be cut that way; otherwise separators are used for the rest and you get a warning.',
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

      <Presets />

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

        <Section title="Bleed" hint="Extra artwork beyond the trim line. Applies to every label.">
          <Row label="Bleed"><NumField className="w-28" value={s.bleed} min={0} max={20} unit="mm" onChange={(n) => set({ bleed: n })} /></Row>
          <p className="text-xs text-slate-500">
            Each label's cell grows by the bleed on every side, so spacing and margins grow with it. Artwork that extends past the trim line in the source PDF is kept, not clipped. Labels keep their exact size; cut marks sit on the trim line.
          </p>
        </Section>

        <Section title="Cutting">
          <Segmented value={s.cut.mode} onChange={(mode) => set({ cut: { ...s.cut, mode } })} options={CUT_MODES} />
          <p className="text-xs text-slate-500">{CUT_HINT[s.cut.mode]}</p>
          <label className="flex items-center gap-2 text-sm">
            <input type="checkbox" checked={s.cut.outline} onChange={(e) => set({ cut: { ...s.cut, outline: e.target.checked } })} />
            Draw a border around every label
          </label>
          {s.cut.outline && <p className="text-xs text-slate-500">Drawn on each label's edge, even when labels touch. Half of the line lies over the artwork, so use it for cutting guidance, not final artwork.</p>}
          <label className="flex items-center gap-2 text-sm">
            <input type="checkbox" checked={s.cut.hideInMargins} onChange={(e) => set({ cut: { ...s.cut, hideInMargins: e.target.checked } })} />
            Hide cut lines in the margins
          </label>
          {s.cut.hideInMargins && <p className="text-xs text-slate-500">Anything drawn outside the page margins{s.sheet.respectPrinterArea ? ' (including the printer\'s non-printable area)' : ''} is left out, so the printer has no reason to shrink the page. Lines are cut off at the margin edge.</p>}
          {(s.cut.mode !== 'none' || s.cut.outline) && (
            <>
              <Row label="Line thickness"><NumField className="w-28" value={s.cut.thickness} min={0.05} max={2} unit="mm" onChange={(n) => set({ cut: { ...s.cut, thickness: n } })} /></Row>
              <Row label="Line colour">
                <input type="color" value={s.cut.color} onChange={(e) => set({ cut: { ...s.cut, color: e.target.value } })} className="h-8 w-14 cursor-pointer rounded border border-slate-300 bg-white p-0.5" />
              </Row>
            </>
          )}
          {s.cut.mode === 'cropMarks' && (
            <>
              <Row label="Mark length"><NumField className="w-28" value={s.cut.markLength} min={0.5} max={20} unit="mm" onChange={(n) => set({ cut: { ...s.cut, markLength: n } })} /></Row>
              <Row label="Offset from label"><NumField className="w-28" value={s.cut.markOffset} min={0} max={20} unit="mm" onChange={(n) => set({ cut: { ...s.cut, markOffset: n } })} /></Row>
              <p className="text-xs text-slate-500">
                Labels need at least {+(2 * s.bleed + s.cut.markOffset + s.cut.markLength).toFixed(2)} mm between them, and {+(s.bleed + s.cut.markOffset + s.cut.markLength).toFixed(2)} mm to the paper edge.
              </p>
            </>
          )}
        </Section>

        <Section title="Filling leftover space" hint="Extra copies placed in space that would otherwise stay empty. They never push a required label to another sheet.">
          <Toggle checked={s.fillLeftover} onChange={(b) => set({ fillLeftover: b })} label="Fill leftover space"
            hint="Uses optional labels and the 'extra copies' set per label on the Labels tab." />
          <Toggle checked={s.autoFill} disabled={!s.fillLeftover} onChange={(b) => set({ autoFill: b })} label="Pick the best-fitting fillers automatically"
            hint="Off: fillers are used in list order. On: the optimizer chooses whichever eligible labels fill the most area." />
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

    </div>
  )
}
