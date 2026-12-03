import { afterEach, describe, expect, it, vi } from 'vitest'
import { invoke } from './core'
import { projectName } from './dialog'

const reply = (body: unknown, ok = true) => ({ ok, status: ok ? 200 : 400, json: async () => body, text: async () => String(body) })
afterEach(() => vi.unstubAllGlobals())

describe('web shell', () => {
  it('sends the same-site header and passes the server\'s sentence on as the error', async () => {
    const fetch = vi.fn(async () => reply('That file is outside the app\'s data folder.', false))
    vi.stubGlobal('fetch', fetch)
    await expect(invoke('library_list')).rejects.toBe('That file is outside the app\'s data folder.')
    // relative to the page, whatever path the plugin is mounted at
    expect(fetch).toHaveBeenCalledWith(expect.stringMatching(/^http:\/\/localhost(:\d+)?\/api\/invoke\/library_list$/), expect.objectContaining({ headers: expect.objectContaining({ 'x-label-layout': '1' }) }))
  })

  it('builds every address from the page, so a mount path is kept', async () => {
    const fetch = vi.fn(async (..._: unknown[]) => reply({ path: '/data/exports/a.pdf', pages: 1, placements: 1 }))
    vi.stubGlobal('fetch', fetch)
    const click = vi.fn(); const link: { href?: string } = {}
    vi.stubGlobal('document', { baseURI: 'https://sales.example.com/pll/label-layout/?job=1', createElement: () => Object.assign(link, { click }) })
    await invoke('export_pdf', {})
    expect(fetch.mock.calls[0][0]).toBe('https://sales.example.com/pll/label-layout/api/invoke/export_pdf')
    expect(link.href).toBe('https://sales.example.com/pll/label-layout/api/download?path=%2Fdata%2Fexports%2Fa.pdf')
  })

  it('a typed project name cannot leave the projects folder', () => {
    expect(projectName('../../etc/my job.labellayout')).toBe('etcmy job')
    expect(projectName('  ..hidden ')).toBe('hidden')
    expect(projectName(null)).toBe('')
  })

  it('tells the embedding page about a finished export, only at its own origin and the ones the server names', async () => {
    const posted = vi.fn()
    vi.stubGlobal('parent', { postMessage: posted })
    vi.stubGlobal('document', { baseURI: 'http://localhost/', createElement: () => ({ click() {} }) })
    vi.stubGlobal('fetch', vi.fn(async (url: string) => reply(url.endsWith('server_info')
      ? { embedOrigins: ['https://sales.example.com'] } : { path: '/data/exports/labels.pdf', pages: 2, placements: 9 })))
    await invoke('export_pdf', { job: 'abc', request: { placements: [{ required: true }, { required: false }, { required: false }] } })
    await vi.waitFor(() => expect(posted).toHaveBeenCalled())
    const message = { source: 'label-layout', type: 'exported', file: 'labels.pdf', pages: 2, labels: 9, fillers: 2, job: 'abc' }
    expect(posted).toHaveBeenCalledWith(message, 'https://sales.example.com')
    expect(posted).toHaveBeenCalledWith(message, window.location.origin)
    expect(posted).toHaveBeenCalledTimes(2)
  })
})
