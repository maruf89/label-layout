import { request } from './core'
import { box } from './modal'

/** Sends PDFs to the server and returns their paths there. Failures are reported and skipped. */
export async function upload(files: File[]): Promise<string[]> {
  const paths: string[] = []
  const failed: string[] = []
  for (const f of files) {
    try {
      const r = await request(`api/upload?name=${encodeURIComponent(f.name)}`, f, 'application/pdf')
      paths.push((await r.json()) as string)
    } catch (e) { failed.push(`${f.name}: ${e}`) }
  }
  if (failed.length) await box(failed.join('\n'))
  return paths
}
