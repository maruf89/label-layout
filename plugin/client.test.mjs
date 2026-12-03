// Run with: npm run test:plugin
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createClient, LabelLayoutError } from './client.mjs'

function fake(reply) {
  const calls = []
  const fetch = async (url, init) => { calls.push({ url, ...init }); return reply(url, init) }
  return { calls, client: createClient({ url: 'http://label-layout:8091/', key: 'k'.repeat(32), fetch }) }
}
const json = (body, status = 200) => new Response(JSON.stringify(body), { status })

test('every call carries the key, and the address has no double slash', async () => {
  const { calls, client } = fake(() => json({ name: 'label-layout' }))
  await client.info()
  assert.equal(calls[0].url, 'http://label-layout:8091/v1/info')
  assert.equal(calls[0].headers.authorization, `Bearer ${'k'.repeat(32)}`)
})

test('artwork goes up as the raw PDF with its name encoded', async () => {
  const { calls, client } = fake(() => json({ id: 'a1' }))
  await client.addArtwork(new Uint8Array([37, 80, 68, 70]), 'Honey 106ml.pdf')
  assert.equal(calls[0].url, 'http://label-layout:8091/v1/artwork?name=Honey%20106ml.pdf')
  assert.equal(calls[0].method, 'POST')
  assert.equal(calls[0].headers['content-type'], 'application/pdf')
  assert.deepEqual([...calls[0].body], [37, 80, 68, 70])
})

test('a job is sent as JSON and print returns the PDF with its counts', async () => {
  const { calls, client } = fake(() => new Response(new Uint8Array([37, 80, 68, 70, 45]), { headers: { 'x-label-layout-pages': '2', 'x-label-layout-labels': '36' } }))
  const job = { labels: [{ artwork: 'a1', sku: 'alma-rosa-110g', quantity: 36, variables: { 'batch-ref': 'LOT 1' } }] }
  const out = await client.print(job)
  assert.deepEqual(JSON.parse(calls[0].body), job)
  assert.equal(calls[0].headers['content-type'], 'application/json')
  assert.equal(out.pdf.toString('latin1'), '%PDF-')
  assert.deepEqual([out.pages, out.labels], [2, 36])
})

test('the plugin\'s sentence becomes the error, with its status', async () => {
  const { client } = fake(() => new Response('"x" has no layer for the SKU "y".', { status: 400 }))
  await assert.rejects(client.print({ labels: [] }), (e) => e instanceof LabelLayoutError && e.status === 400 && e.message === '"x" has no layer for the SKU "y".')
})

test('an unreachable plugin is reported as such', async () => {
  const client = createClient({ url: 'http://nowhere', key: 'k'.repeat(32), fetch: async () => { throw new Error('connect ECONNREFUSED') } })
  await assert.rejects(client.info(), (e) => e.status === 0 && /not reachable/.test(e.message))
})

test('variables and plugin settings use the documented routes', async () => {
  const { calls, client } = fake(() => json({}))
  await client.setVariables('a1', ['batch-date', 'batch-ref']); await client.settings(); await client.setSettings({ variableNames: ['batch-date'] })
  assert.deepEqual(calls.map((c) => `${c.method} ${c.url.replace('http://label-layout:8091', '')}`), ['PUT /v1/artwork/a1/variables', 'GET /v1/settings', 'PUT /v1/settings'])
  assert.deepEqual(JSON.parse(calls[0].body), ['batch-date', 'batch-ref'])
  assert.deepEqual(JSON.parse(calls[2].body), { variableNames: ['batch-date'] })
})

test('links and SKU mappings use the documented routes', async () => {
  const { calls, client } = fake(() => json({ url: 'u' }))
  await client.openJob({ labels: [] }); await client.openScreens(); await client.setSkus('a/b', { x: 'y' })
  assert.deepEqual(calls.map((c) => `${c.method} ${c.url.replace('http://label-layout:8091', '')}`), ['POST /v1/jobs', 'POST /v1/sessions', 'PUT /v1/artwork/a%2Fb/skus'])
})

test('createClient refuses to start without an address and key', () => {
  assert.throws(() => createClient({ url: 'http://x' }))
})

test('openScreens sends the SKU as the body, and nothing without one', async () => {
  const { calls, client } = fake(() => json({ url: 'u' }))
  await client.openScreens(); await client.openScreens({}); await client.openScreens({ sku: 'alma-rosa-110g' })
  assert.deepEqual(calls.map((c) => c.body), [undefined, undefined, '{"sku":"alma-rosa-110g"}'])
  assert.equal(calls[2].headers['content-type'], 'application/json')
  assert.equal(calls[0].headers['content-type'], undefined)
})

test('filler fields travel with the job', async () => {
  const { calls, client } = fake(() => json({ url: 'u' }))
  const job = { fill: 'priority', labels: [{ artwork: 'a1', optional: true, quantity: 9 }, { artwork: 'a1', maxExtra: 3 }] }
  await client.openJob(job)
  assert.deepEqual(JSON.parse(calls[0].body), job)
})

test('the page helper hands the filler count to onExported', async () => {
  const { readFileSync } = await import('node:fs')
  let listener
  const frame = { style: {}, contentWindow: {}, remove() {} }
  const window = { addEventListener: (_, f) => { listener = f }, removeEventListener() {} }
  new Function('window', 'document', 'location', readFileSync(new URL('./embed.js', import.meta.url), 'utf8'))(
    window, { createElement: () => frame }, { href: 'https://host.example.com/' })
  let got
  window.LabelLayout.mount({ replaceChildren() {} }, 'https://labels.example.com/?ticket=t', { onExported: (e) => { got = e } })
  listener({ source: frame.contentWindow, origin: 'https://labels.example.com', data: { source: 'label-layout', type: 'exported', file: 'l.pdf', pages: 1, labels: 7, fillers: 3, job: 'abc' } })
  assert.deepEqual(got, { file: 'l.pdf', pages: 1, labels: 7, fillers: 3, job: 'abc' })
})

test('job results and previews use the documented routes', async () => {
  const { calls, client } = fake(() => json({ exports: [] }))
  await client.jobResult('a/b'); const pdf = await client.preview('a1', 'x y')
  assert.deepEqual(calls.map((c) => `${c.method} ${c.url.replace('http://label-layout:8091', '')}`), ['GET /v1/jobs/a%2Fb', 'GET /v1/preview?artwork=a1&sku=x%20y'])
  assert.ok(Buffer.isBuffer(pdf))
})

test('presets use the documented routes', async () => {
  const { calls, client } = fake(() => json({}))
  await client.presets(); await client.preset('a b'); await client.savePreset('a b', { bleed: 1 }); await client.deletePreset('a b'); await client.setDefaultPreset(null)
  assert.deepEqual(calls.map((c) => `${c.method} ${c.url.replace('http://label-layout:8091', '')}`),
    ['GET /v1/presets', 'GET /v1/presets/a%20b', 'PUT /v1/presets/a%20b', 'DELETE /v1/presets/a%20b', 'PUT /v1/default-preset'])
  assert.equal(calls[4].body, '{"name":null}')
})
