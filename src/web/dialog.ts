// Web version: replaces `@tauri-apps/plugin-dialog`. Files come from the browser's picker and are
// uploaded; projects are kept on the server so they open from any device.
import { invoke } from './core'
import { box } from './modal'
import { upload } from './upload'

interface Options { multiple?: boolean; directory?: boolean; defaultPath?: string; filters?: { name: string; extensions: string[] }[] }
interface Info { projects: string; exports: string }

const info = () => invoke<Info>('server_info')
const baseName = (p: string) => p.split('/').pop() ?? p
/** A typed project name made safe: no folders, no leading dots, no extension. */
export const projectName = (typed: string | null) => typed?.replace(/\.labellayout$/i, '').replace(/[\\/]/g, '').trim().replace(/^\.+/, '').trim() ?? ''
const isProject = (o: Options) => !!o.filters?.[0]?.extensions.includes('labellayout')

/** Must run directly from a click, or the browser will not show its file picker. */
function pickFiles(multiple: boolean): Promise<File[]> {
  return new Promise((resolve) => {
    const input = document.createElement('input')
    input.type = 'file'
    input.accept = '.pdf,application/pdf'
    input.multiple = multiple
    input.onchange = () => resolve([...(input.files ?? [])])
    input.oncancel = () => resolve([])
    input.click()
  })
}

function pickProject(names: string[]): Promise<string | null> {
  return new Promise((resolve) => {
    const d = document.createElement('dialog')
    d.className = 'm-auto w-96 rounded-2xl p-5 shadow-2xl backdrop:bg-slate-900/40'
    const title = document.createElement('h2')
    title.className = 'mb-3 text-lg font-semibold'
    title.textContent = names.length ? 'Open a project' : 'No saved projects yet'
    d.append(title)
    const button = (text: string, value: string, className: string) => {
      const b = document.createElement('button')
      b.className = className
      b.textContent = text
      b.onclick = () => d.close(value)
      d.append(b)
    }
    for (const n of names) button(n, n, 'block w-full rounded-md px-3 py-2 text-left text-sm hover:bg-slate-100')
    button('Cancel', '', 'mt-3 rounded-md border border-slate-300 px-3 py-1.5 text-sm')
    d.onclose = () => { d.remove(); resolve(d.returnValue || null) }
    document.body.append(d)
    d.showModal()
  })
}

export async function open(o: Options = {}): Promise<string | string[] | null> {
  if (o.directory) return null // the server decides where exports go
  if (isProject(o)) {
    const name = await pickProject(await invoke<string[]>('list_projects'))
    return name ? `${(await info()).projects}/${name}.labellayout` : null
  }
  const files = await pickFiles(!!o.multiple)
  const paths = await upload(files)
  if (!paths.length) return null
  return o.multiple ? paths : paths[0]
}

export async function save(o: Options = {}): Promise<string | null> {
  const suggested = baseName(o.defaultPath ?? '')
  if (!isProject(o)) return `${(await info()).exports}/${suggested || 'download'}`
  const name = projectName(await box('Project name', { input: suggested.replace(/\.labellayout$/i, ''), cancel: true }))
  if (!name) return null
  const { projects } = await info()
  const exists = (await invoke<string[]>('list_projects')).includes(name)
  if (exists && (await box(`Replace the project "${name}"?`, { cancel: true })) === null) return null
  return `${projects}/${name}.labellayout`
}

export async function ask(message: string, _options?: unknown): Promise<boolean> {
  return (await box(message, { cancel: true })) !== null
}
