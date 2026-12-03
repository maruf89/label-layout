// Web version: replaces `@tauri-apps/api/core` (see vite.config.ts). Same calls, over HTTP.

/** Addresses are relative to the page, so the screens work at any path they are mounted on (a proxy may strip it). */
const here = (path: string) => new URL(path, document.baseURI).href

export async function request(path: string, body: BodyInit, type = 'application/json'): Promise<Response> {
  // the custom header tells the server this request comes from our own page
  const r = await fetch(here(path), { method: 'POST', body, headers: { 'content-type': type, 'x-label-layout': '1' } })
  if (!r.ok) throw (await r.text()) || `The server answered ${r.status}.`
  return r
}

let hostOrigins: Promise<string[]> | undefined
/** Tells the page that embeds us (if any, and if the server allows it) what just happened. */
function notifyHost(message: Record<string, unknown>) {
  if (window.parent === window) return
  // the embedding page is usually on our own origin (the plugin is mounted on the host's site)
  hostOrigins ??= invoke<{ embedOrigins: string[] }>('server_info').then((i) => [window.location.origin, ...i.embedOrigins]).catch(() => [window.location.origin])
  void hostOrigins.then((origins) => origins.forEach((o) => window.parent.postMessage({ source: 'label-layout', ...message }, o)))
}

export function download(path: string) {
  const a = document.createElement('a')
  a.href = here(`api/download?path=${encodeURIComponent(path)}`)
  a.download = ''
  a.click()
}

export async function invoke<T>(cmd: string, args?: unknown, options?: { headers?: Record<string, string> }): Promise<T> {
  if (args instanceof Uint8Array) {
    const path = options?.headers?.path ?? '' // already percent-encoded
    await request(`api/write_png?path=${path}`, args as BufferSource, 'image/png')
    download(decodeURIComponent(path))
    return undefined as T
  }
  const r = await request(`api/invoke/${cmd}`, JSON.stringify(args ?? {}))
  if (cmd === 'read_pdf_bytes' || cmd === 'preview_label') return (await r.arrayBuffer()) as T
  const out = await r.json()
  // anything the desktop app writes to a chosen folder is handed to the browser to save
  if (cmd === 'export_pdf') {
    const done = out as { path: string; pages: number; placements: number }
    download(done.path)
    const sent = (args as { request?: { placements?: { required: boolean }[] } } | undefined)?.request?.placements ?? []
    notifyHost({ type: 'exported', file: done.path.split('/').pop(), pages: done.pages, labels: done.placements, fillers: sent.filter((p) => !p.required).length, job: (args as { job?: string | null } | undefined)?.job ?? undefined })
  }
  if (cmd === 'write_svg') download((args as { path: string }).path)
  return out as T
}
