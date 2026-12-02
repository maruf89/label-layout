// Browsers block alert/confirm/prompt inside a frame from another site, and the screens can be
// embedded, so the web version asks with its own dialog.

/** Resolves to the typed text (or "ok") on OK, null on Cancel. */
export function box(message: string, o: { input?: string; cancel?: boolean } = {}): Promise<string | null> {
  return new Promise((resolve) => {
    const d = document.createElement('dialog')
    d.className = 'm-auto w-96 rounded-2xl p-5 shadow-2xl backdrop:bg-slate-900/40'
    const text = document.createElement('p')
    text.className = 'mb-3 whitespace-pre-line text-sm text-slate-800'
    text.textContent = message
    d.append(text)
    let input: HTMLInputElement | undefined
    if (o.input !== undefined) {
      input = document.createElement('input')
      input.value = o.input
      input.className = 'mb-3 w-full rounded-md border border-slate-300 px-2 py-1.5 text-sm'
      input.onkeydown = (e) => { if (e.key === 'Enter') d.close('ok') }
      d.append(input)
    }
    const row = document.createElement('div')
    row.className = 'flex justify-end gap-2'
    const button = (label: string, value: string, primary: boolean) => {
      const b = document.createElement('button')
      b.textContent = label
      b.className = primary ? 'rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white' : 'rounded-md border border-slate-300 px-3 py-1.5 text-sm'
      b.onclick = () => d.close(value)
      row.append(b)
    }
    if (o.cancel) button('Cancel', '', false)
    button('OK', 'ok', true)
    d.append(row)
    d.onclose = () => { d.remove(); resolve(d.returnValue === 'ok' ? (input ? input.value : 'ok') : null) }
    document.body.append(d)
    d.showModal()
    input?.focus()
  })
}
