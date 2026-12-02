import { useState } from 'react'

export const allTags = (lists: string[][]): { tag: string; count: number }[] => {
  const m = new Map<string, { tag: string; count: number }>()
  for (const list of lists) for (const t of list) {
    const k = t.toLowerCase()
    const cur = m.get(k)
    if (cur) cur.count++; else m.set(k, { tag: t, count: 1 })
  }
  return [...m.values()].sort((a, b) => a.tag.localeCompare(b.tag, undefined, { sensitivity: 'base' }))
}

export const hasTag = (tags: string[], t: string) => tags.some((x) => x.toLowerCase() === t.toLowerCase())

/** Editable list of tag chips with suggestions from the tags already in use. */
export function TagInput({ tags, onChange, suggestions, placeholder = 'Add tags…', listId = 'tag-suggestions' }: { tags: string[]; onChange: (t: string[]) => void; suggestions: string[]; placeholder?: string; listId?: string }) {
  const [text, setText] = useState('')
  const commit = (raw: string) => {
    const add = raw.split(',').map((t) => t.trim()).filter((t) => t && !hasTag(tags, t))
    if (add.length) onChange([...tags, ...add])
    setText('')
  }
  return (
    <div className="flex flex-wrap items-center gap-1.5 rounded-md border border-slate-300 bg-white px-2 py-1.5 focus-within:border-indigo-500 focus-within:ring-1 focus-within:ring-indigo-500">
      {tags.map((t) => (
        <span key={t} className="inline-flex items-center gap-1 rounded-full bg-indigo-50 px-2 py-0.5 text-xs text-indigo-800">
          {t}
          <button type="button" className="text-indigo-400 hover:text-indigo-700" title={`Remove "${t}"`} onClick={() => onChange(tags.filter((x) => x !== t))}>✕</button>
        </span>
      ))}
      <input
        list={listId} value={text} placeholder={tags.length ? '' : placeholder}
        onChange={(e) => (e.target.value.endsWith(',') ? commit(e.target.value) : setText(e.target.value))}
        onKeyDown={(e) => {
          if (e.key === 'Enter') { e.preventDefault(); commit(text) }
          else if (e.key === 'Backspace' && text === '' && tags.length) onChange(tags.slice(0, -1))
        }}
        onBlur={() => text.trim() && commit(text)}
        className="min-w-[80px] flex-1 bg-transparent text-sm outline-none"
      />
      <datalist id={listId}>{suggestions.filter((s) => !hasTag(tags, s)).map((s) => <option key={s} value={s} />)}</datalist>
    </div>
  )
}

/** Clickable tag chips used to filter a list (a label must carry every selected tag). */
export function TagFilter({ tags, selected, onToggle, onClear, untagged }: {
  tags: { tag: string; count: number }[]; selected: string[]; onToggle: (t: string) => void; onClear: () => void
  untagged?: { count: number; active: boolean; onToggle: () => void }
}) {
  if (tags.length === 0 && !untagged?.count) return null
  const chip = (on: boolean) => `rounded-full border px-2.5 py-0.5 text-xs transition ${on ? 'border-indigo-600 bg-indigo-600 text-white' : 'border-slate-300 bg-white text-slate-600 hover:border-slate-400'}`
  return (
    <div className="flex flex-wrap items-center gap-1.5">
      {tags.map(({ tag, count }) => (
        <button key={tag} type="button" onClick={() => onToggle(tag)} className={chip(hasTag(selected, tag))}>
          {tag} <span className="opacity-60">{count}</span>
        </button>
      ))}
      {untagged && untagged.count > 0 && (
        <button type="button" onClick={untagged.onToggle} className={chip(untagged.active)}>untagged <span className="opacity-60">{untagged.count}</span></button>
      )}
      {(selected.length > 0 || untagged?.active) && <button type="button" onClick={onClear} className="px-1 text-xs text-indigo-600 hover:underline">clear</button>}
    </div>
  )
}
