import { useEffect, useState, type ReactNode } from 'react'

export function Button({ variant = 'default', className = '', ...p }: React.ButtonHTMLAttributes<HTMLButtonElement> & { variant?: 'default' | 'primary' | 'ghost' | 'danger' }) {
  const base = 'inline-flex items-center justify-center gap-1.5 rounded-md px-3 py-1.5 text-sm font-medium transition disabled:opacity-40 disabled:pointer-events-none'
  const v = {
    default: 'bg-white border border-slate-300 hover:bg-slate-50 text-slate-700',
    primary: 'bg-indigo-600 hover:bg-indigo-500 text-white shadow-sm',
    ghost: 'hover:bg-slate-200/70 text-slate-600',
    danger: 'text-slate-400 hover:text-red-600 hover:bg-red-50',
  }[variant]
  return <button {...p} className={`${base} ${v} ${className}`} />
}

export function NumField({ value, onChange, min, max, unit, integer, className = '', disabled }: {
  value: number; onChange: (n: number) => void; min?: number; max?: number; unit?: string; integer?: boolean; className?: string; disabled?: boolean
}) {
  const show = (n: number) => String(+n.toFixed(3))
  const [text, setText] = useState(show(value))
  useEffect(() => { if (Number(text.replace(',', '.')) !== value) setText(show(value)) }, [value]) // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <div className={`relative ${className}`}>
      <input
        type="text" inputMode="decimal" disabled={disabled} value={text}
        onChange={(e) => {
          setText(e.target.value)
          let n = Number(e.target.value.replace(',', '.'))
          if (e.target.value.trim() === '' || !Number.isFinite(n)) return
          if (integer) n = Math.round(n)
          if (min !== undefined) n = Math.max(min, n)
          if (max !== undefined) n = Math.min(max, n)
          onChange(n)
        }}
        onBlur={() => setText(show(value))}
        className={`w-full rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm tabular-nums text-right focus:border-indigo-500 focus:outline-none focus:ring-1 focus:ring-indigo-500 disabled:bg-slate-100 ${unit ? 'pr-8' : ''}`}
      />
      {unit && <span className="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 text-xs text-slate-400">{unit}</span>}
    </div>
  )
}

export function Toggle({ checked, onChange, label, hint, disabled }: { checked: boolean; onChange: (b: boolean) => void; label: string; hint?: string; disabled?: boolean }) {
  return (
    <label className={`flex cursor-pointer items-start gap-3 py-1 ${disabled ? 'opacity-40 pointer-events-none' : ''}`}>
      <button
        type="button" role="switch" aria-checked={checked} onClick={() => onChange(!checked)}
        className={`relative mt-0.5 h-5 w-9 shrink-0 rounded-full transition ${checked ? 'bg-indigo-600' : 'bg-slate-300'}`}
      >
        <span className={`absolute top-0.5 h-4 w-4 rounded-full bg-white shadow transition ${checked ? 'left-[18px]' : 'left-0.5'}`} />
      </button>
      <span className="text-sm leading-5">
        {label}
        {hint && <span className="block text-xs text-slate-500">{hint}</span>}
      </span>
    </label>
  )
}

export function Section({ title, children, hint }: { title: string; children: ReactNode; hint?: string }) {
  return (
    <section className="rounded-xl border border-slate-200 bg-white p-5 shadow-sm">
      <h3 className="text-sm font-semibold text-slate-900">{title}</h3>
      {hint && <p className="mt-0.5 text-xs text-slate-500">{hint}</p>}
      <div className="mt-4 space-y-3">{children}</div>
    </section>
  )
}

export function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-4">
      <span className="text-sm text-slate-600">{label}</span>
      {children}
    </div>
  )
}

export function Segmented<T extends string>({ value, options, onChange }: { value: T; options: { value: T; label: string }[]; onChange: (v: T) => void }) {
  return (
    <div className="inline-flex rounded-md border border-slate-300 bg-slate-100 p-0.5">
      {options.map((o) => (
        <button
          key={o.value} type="button" onClick={() => onChange(o.value)}
          className={`rounded px-3 py-1 text-sm transition ${value === o.value ? 'bg-white text-slate-900 shadow-sm' : 'text-slate-500 hover:text-slate-800'}`}
        >{o.label}</button>
      ))}
    </div>
  )
}

export function Spinner() {
  return <span className="inline-block h-4 w-4 animate-spin rounded-full border-2 border-white/40 border-t-white" />
}
