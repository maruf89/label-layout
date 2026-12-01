import { useEffect, useMemo, useState } from 'react'
import { save } from '@tauri-apps/plugin-dialog'
import { api, errorText } from '../lib/api'
import { labelTemplateSvg, sheetFileName, sheetSvg, svgDataUrl, templateFileName } from '../lib/templateSvg'
import type { TemplateOption, TemplateReport } from '../lib/types'
import { commonValue, hasWhitespace } from '../lib/whitespace'
import { fmt, useStore } from '../store'
import { Button, NumField, Section } from './ui'
import { AllSides } from './WhitespaceEditor'

type Sort = 'use' | 'count' | 'size'
const keyOf = (o: TemplateOption) => `${o.width}x${o.height}-${o.cols}x${o.rows}-${o.rotated}`

const RATIOS: [string, number][] = [['1:1', 1], ['3:2', 1.5], ['4:3', 4 / 3], ['2:1', 2], ['3:1', 3]]

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return <label className="block space-y-0.5 text-xs text-slate-500"><span>{label}</span>{children}</label>
}

export default function TemplateTab() {
  const { template, setTemplate, settings, setTab, setNotice } = useStore()
  const [report, setReport] = useState<TemplateReport | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [sort, setSort] = useState<Sort>('use')
  const [selected, setSelected] = useState<string | null>(null)
  const ws = template.whitespace
  const locked = template.ratio != null
  const [lastRatio, setLastRatio] = useState(template.ratio ?? 1.5)

  const invalid = template.minW > template.maxW || template.minH > template.maxH
    ? 'The smallest size cannot be larger than the largest size.' : null

  // Recalculate a moment after the last change.
  const sig = JSON.stringify([template, settings])
  useEffect(() => {
    if (invalid) { setError(invalid); return }
    let alive = true
    setBusy(true)
    const t = setTimeout(() => {
      api.recommendTemplates(settings, template)
        .then((r) => { if (alive) { setReport(r); setError(null) } })
        .catch((e) => { if (alive) { setError(errorText(e)); setReport(null) } })
        .finally(() => { if (alive) setBusy(false) })
    }, 250)
    return () => { alive = false; clearTimeout(t) }
  }, [sig]) // eslint-disable-line react-hooks/exhaustive-deps

  const options = useMemo(() => {
    const o = [...(report?.options ?? [])]
    if (sort === 'count') o.sort((a, b) => b.perSheet - a.perSheet || b.paperUtilization - a.paperUtilization)
    else if (sort === 'size') o.sort((a, b) => b.width * b.height - a.width * a.height || b.perSheet - a.perSheet)
    return o
  }, [report, sort])
  const chosen = options.find((o) => keyOf(o) === selected) ?? options[0] ?? null

  const download = async (name: string, svg: string) => {
    try {
      const path = await save({ defaultPath: name, filters: [{ name: 'SVG image', extensions: ['svg'] }] })
      if (!path) return
      await api.writeSvg(path, svg)
      setNotice({ kind: 'info', text: `Saved ${path}` })
    } catch (e) { setNotice({ kind: 'error', text: errorText(e) }) }
  }

  const sheet = settings.sheet
  const gain = report && report.options[0] ? report.options.reduce((m, o) => Math.max(m, o.perSheet), 0) - report.plainBestCount : 0
  const num = (field: 'minW' | 'maxW' | 'minH' | 'maxH') => (
    <NumField value={template[field]} min={1} max={5000} unit="mm" onChange={(n) => setTemplate({ [field]: n })} />
  )

  return (
    <div className="flex h-full min-h-0">
      <div className="w-[320px] shrink-0 space-y-4 overflow-y-auto border-r border-slate-200 bg-slate-50/50 p-5">
        <Section title="Label size range" hint="The sizes you could live with. The maker finds the ones that fit the sheet best.">
          <div className="grid grid-cols-2 gap-3">
            <Field label="Width, smallest">{num('minW')}</Field>
            <Field label="Width, largest">{num('maxW')}</Field>
            <Field label="Height, smallest">{num('minH')}</Field>
            <Field label="Height, largest">{num('maxH')}</Field>
          </div>
          {invalid && <p className="text-xs text-red-600">{invalid}</p>}
          <label className="flex items-center gap-2 text-sm text-slate-700">
            <input type="checkbox" checked={locked} onChange={(e) => setTemplate({ ratio: e.target.checked ? lastRatio : null })} />
            Lock ratio (width ÷ height)
          </label>
          {locked && (
            <div className="space-y-2">
              <NumField value={template.ratio ?? 1} min={0.05} max={20} onChange={(n) => { setLastRatio(n); setTemplate({ ratio: n }) }} />
              <div className="flex flex-wrap gap-1.5">
                {RATIOS.map(([label, r]) => (
                  <button key={label} onClick={() => { setLastRatio(r); setTemplate({ ratio: r }) }}
                    className={`rounded-md border px-2 py-0.5 text-xs ${Math.abs((template.ratio ?? 0) - r) < 1e-6 ? 'border-indigo-500 bg-indigo-50 text-indigo-700' : 'border-slate-300 bg-white text-slate-600'}`}>{label}</button>
                ))}
              </div>
              <p className="text-xs text-slate-500">Every option keeps this shape and stays inside both ranges. 2 means twice as wide as tall.</p>
            </div>
          )}
        </Section>

        <Section title="White space" hint="The blank border your artwork will keep inside each label. The outer labels may overlap it with the paper margin.">
          <div className="grid grid-cols-3 items-end gap-2">
            <span />
            <Field label="Top"><NumField value={ws.top} min={0} max={500} unit="mm" onChange={(n) => setTemplate({ whitespace: { ...ws, top: n } })} /></Field>
            <span />
            <Field label="Left"><NumField value={ws.left} min={0} max={500} unit="mm" onChange={(n) => setTemplate({ whitespace: { ...ws, left: n } })} /></Field>
            <span />
            <Field label="Right"><NumField value={ws.right} min={0} max={500} unit="mm" onChange={(n) => setTemplate({ whitespace: { ...ws, right: n } })} /></Field>
            <span />
            <Field label="Bottom"><NumField value={ws.bottom} min={0} max={500} unit="mm" onChange={(n) => setTemplate({ whitespace: { ...ws, bottom: n } })} /></Field>
            <span />
          </div>
          <div className="flex items-center gap-2 text-sm text-slate-600">
            All sides <AllSides value={ws} onChange={(v) => setTemplate({ whitespace: { top: v, right: v, bottom: v, left: v } })} />
          </div>
        </Section>

        <Section title="Sheet" hint="Taken from your Settings.">
          <div className="text-sm text-slate-700">
            {fmt(sheet.width)} × {fmt(sheet.height)} mm · margins {commonValue(sheet.margins) !== null ? `${fmt(sheet.margins.top)} mm` : 'custom'}
            <div className="text-xs text-slate-500">
              spacing {fmt(settings.spacingX)} × {fmt(settings.spacingY)} mm{settings.bleed > 0 ? ` · bleed ${fmt(settings.bleed)} mm` : ''}{settings.cut.mode !== 'none' ? ' · cutting marks on' : ''}{settings.allowRotation ? ' · turned labels allowed' : ''}
            </div>
          </div>
          <Button onClick={() => setTab('settings')}>Change in Settings</Button>
        </Section>
      </div>

      <div className="flex min-w-0 flex-1 flex-col gap-3 p-6">
        <div className="flex flex-wrap items-center gap-3">
          <h2 className="text-base font-semibold text-slate-900">Recommended label sizes</h2>
          {busy && <span className="text-xs text-slate-400">calculating…</span>}
          <select value={sort} onChange={(e) => setSort(e.target.value as Sort)} className="ml-auto rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm">
            <option value="use">Most paper used</option>
            <option value="count">Most labels per sheet</option>
            <option value="size">Largest label</option>
          </select>
        </div>
        {error && <div className="rounded-lg bg-red-50 p-3 text-sm text-red-700">{error}</div>}
        {report && !error && (
          <p className="text-sm text-slate-600">
            {report.options.length > 0 && hasWhitespace(ws) && (
              <>Best with white space: <b className="text-slate-900">{Math.max(...report.options.map((o) => o.perSheet))} labels</b>, {Math.max(...report.options.map((o) => o.paperUtilization)).toFixed(1)}% of the paper.
                {' '}Without it: {report.plainBestCount} labels, {report.plainBestUtilization.toFixed(1)}%.{gain > 0 && <b className="text-emerald-700"> +{gain} per sheet.</b>}</>
            )}
          </p>
        )}
        {report?.warnings.map((w, i) => <div key={i} className="rounded-lg bg-amber-50 p-3 text-sm text-amber-800">⚠ {w}</div>)}

        <div className="min-h-0 flex-1 overflow-auto">
          <div className="grid grid-cols-[repeat(auto-fill,minmax(200px,1fr))] gap-3">
            {options.map((o) => (
              <button key={keyOf(o)} onClick={() => setSelected(keyOf(o))}
                className={`rounded-xl border bg-white p-3 text-left shadow-sm transition hover:shadow ${chosen && keyOf(chosen) === keyOf(o) ? 'border-indigo-500 ring-2 ring-indigo-200' : 'border-slate-200'}`}>
                <img src={svgDataUrl(sheetSvg(o, settings, ws))} alt="" className="mx-auto h-36 rounded border border-slate-200" draggable={false} />
                <div className="mt-2 text-sm font-semibold text-slate-900">{fmt(o.width)} × {fmt(o.height)} mm</div>
                <div className="text-xs text-slate-600">{o.cols} × {o.rows} = <b>{o.perSheet}</b> per sheet{o.rotated ? ' · turned' : ''}</div>
                <div className="text-xs text-slate-500">{o.paperUtilization.toFixed(1)}% of the paper</div>
              </button>
            ))}
          </div>
        </div>
      </div>

      {chosen && (
        <aside className="w-[360px] shrink-0 space-y-4 overflow-y-auto border-l border-slate-200 bg-white p-5">
          <h3 className="text-sm font-semibold text-slate-900">Label template</h3>
          <div className="flex justify-center rounded-lg bg-slate-100 p-4">
            <img src={svgDataUrl(labelTemplateSvg(chosen.width, chosen.height, ws, settings.bleed))} alt="Label template"
              className="max-h-56 max-w-full bg-white shadow-sm" draggable={false} />
          </div>
          <div>
            <div className="text-lg font-semibold tabular-nums text-slate-900">{fmt(chosen.width)} × {fmt(chosen.height)} mm</div>
            <div className="text-sm text-slate-600">{chosen.cols} × {chosen.rows} = {chosen.perSheet} per sheet · {chosen.paperUtilization.toFixed(1)}% of the paper</div>
          </div>
          {chosen.rotated && <p className="rounded bg-sky-50 p-2 text-xs text-sky-800">On the sheet this label is turned 90° clockwise. Design it upright, as shown. Rotation is handled when you lay it out.</p>}
          {Object.values(chosen.marginUse).some((v) => v > 0.005) && (
            <p className="text-xs text-slate-500">
              Reaches into the page margin by {(['left', 'top', 'right', 'bottom'] as const).filter((k) => chosen.marginUse[k] > 0.005).map((k) => `${k} ${fmt(chosen.marginUse[k])}`).join(', ')} mm,
              which only works because that edge of the label stays blank.
            </p>
          )}
          <div className="space-y-2">
            <Button variant="primary" className="w-full" onClick={() => void download(templateFileName(chosen), labelTemplateSvg(chosen.width, chosen.height, ws, settings.bleed))}>
              Download label template (.svg)
            </Button>
            <Button className="w-full" onClick={() => void download(sheetFileName(chosen), sheetSvg(chosen, settings, ws))}>Download sheet layout (.svg)</Button>
          </div>
          <ul className="space-y-1 text-xs text-slate-500">
            <li><span className="mr-1.5 inline-block h-2 w-2 rounded-sm" style={{ background: '#e6007e' }} />Pink line: trim (cut) edge</li>
            {hasWhitespace(ws) && <li><span className="mr-1.5 inline-block h-2 w-2 rounded-sm" style={{ background: '#0096d6' }} />Blue dashes and shading: the blank border, keep artwork inside</li>}
            {settings.bleed > 0 && <li><span className="mr-1.5 inline-block h-2 w-2 rounded-sm bg-slate-400" />Grey dashes: bleed ({fmt(settings.bleed)} mm)</li>}
            <li>Guides are on separate layers; hide or delete them before exporting your artwork.</li>
          </ul>
        </aside>
      )}
    </div>
  )
}
