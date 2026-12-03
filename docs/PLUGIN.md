# Label Layout as a plugin

For the developer wiring another application (the website) to Label Layout. Label Layout keeps
the artwork, lays labels out on sheets and writes a verified, print-ready PDF. The host keeps the
products, batches and users, and decides who may print.

It is one Docker container with **two sides on two ports**, so what is private cannot be reached
by mistake:

| | **Public side** (port 8090) | **Private side** (port 8091) |
|---|---|---|
| For | users' browsers | the host's backend only |
| What | the screens and the calls they make | artwork, SKU names, headless printing, one-time links (`/v1/*`) |
| Reached | on its own origin, such as `labels.example.com`, through a reverse proxy | over a Docker network or `127.0.0.1`; **never proxied** |
| Protected by | a session: a one-time link from the backend (or an optional password) | the API key |
| Published by compose | `127.0.0.1:8090` | not at all |

The host never touches the plugin's files. The plugin's own volume holds the artwork library,
sheet-settings presets, projects, uploads, exports and stored jobs; the host refers to artwork
by **id** and to products by **SKU**.

```
 user's browser ── host page ── embed.js ───────────────┐ iframe at https://labels.example.com/?job=…&ticket=…
        │                                               ▼
   host backend ── client.mjs ── private API (8091) ── public side (8090) ◀── host's nginx
        (signed-in user, role check)   key, never in a browser         one-time link logs the user in
```

## Where to serve it: its own origin

**Serve the public side from its own origin**, not from a path on the host's origin. A frame on
the same origin as the host page can read the host's `localStorage`, including its login tokens
(and call the host's API as the user), so any flaw in the plugin would reach the whole host.

| | Host page | Plugin | `PUBLIC_URL` | `EMBED_ORIGINS` |
|---|---|---|---|---|
| Production | `https://sales.example.com` | `https://labels.example.com` | `https://labels.example.com/` | `https://sales.example.com` |
| Local | `http://localhost:8080` | `http://localhost:8090` | `http://localhost:8090/` | `http://localhost:8080` |

The two must be **the same site**: same scheme and same registrable domain (ports and
sub-domains may differ). The login cookie is `HttpOnly; SameSite=Strict` and belongs to the
plugin's host only; a same-site frame sends it, a frame on an unrelated domain does not. (Browsers
do not separate cookies by port, so locally the host's server also receives the cookie; its
scripts cannot read it.)

## Install

1. `cp .env.example .env` and set `LABEL_API_KEY` (`openssl rand -hex 32`), `PUBLIC_URL` and
   `EMBED_ORIGINS` as in the table above. Leave `LABEL_PASSWORD` empty: then the screens open only
   from links the backend makes.
2. `docker compose up -d` (pulls `ghcr.io/maruf89/label-layout`) or `docker compose up -d --build`.
3. **Publish it**: point `labels.<your domain>` at the server and use `deploy/nginx.conf.example`
   (its own server block, with a certificate). Locally nothing is needed.
4. **Let the backend reach the private side.** The compose file creates a network
   `saulaya-plugins`. In the host's compose file:
   ```yaml
   services:
     directus: { networks: [default, saulaya-plugins] }   # the backend that calls the plugin
   networks:
     saulaya-plugins: { external: true }
   ```
   Then the private API is `http://label-layout:8091`. A backend outside Docker uses the
   commented `127.0.0.1:8091` line in `docker-compose.yml` instead.

Mounting at a path on the host's origin (`/pll/label-layout/`, `deploy/nginx.plugin.conf.example`)
still works, but gives up the separation above; use it only if you accept that.

Copy `plugin/client.mjs` (+ `client.d.ts`) next to the backend code and `plugin/embed.js` next to
the dashboard's scripts. Both are single files without dependencies.

## Using it from the host

Backend (Node 18+), once per artwork file and whenever it changes:

```js
import { createClient } from './client.mjs'
const labels = createClient({ url: 'http://label-layout:8091', key: process.env.LABEL_API_KEY })

await labels.setSettings({ variableNames: ['batch-date', 'batch-ref'] })   // once: what new artwork takes as variables

const art = await labels.addArtwork(pdfBuffer, 'Honey-106ml.pdf')   // same file again → same entry
art.layers          // [{ name, role: 'product'|'variable'|'visible'|'hidden'|'caption', on, text }]
art.variableLayers  // ['batch-date', 'batch-ref']  ← what the host has to fill in, by layer name
// the products are the layers with role 'product': connect them to your SKUs
await labels.setSkus(art.id, { 'digestive-fire-220g': 'digestive-fire-212ml' })  // only where names differ
```

Printing, headless (the host keeps the PDF):

```js
const { pdf, pages, labels: n } = await labels.print({
  labels: [{ artwork: art.id, sku: 'alma-rosa-110g', quantity: 36,
             variables: { 'batch-date': '01/12/2027', 'batch-ref': 'LOT 261201-1' } }],
  preset: 'A4 sticker sheet',
})
```

Printing with the screens (preview, sheet settings, adjust by hand, export). In the backend, after
checking the user's role:

```js
const { url } = await labels.openJob(job)       // absolute when PUBLIC_URL is set; a one-time link, 5 minutes
```

In the dashboard page:

```js
const view = LabelLayout.mount(document.getElementById('labels'), url, {
  onExported: ({ file, pages, labels, fillers, job }) => { /* the user exported a PDF; `fillers` of `labels` were optional labels or extra copies; `job` is the id from openJob */ },
})
```

The link logs the browser in to the plugin only (see the cookie above) and opens the job with its
preview. Mint a new link for every opening.
The `exported` message comes from the user's browser, so treat it only as a hint to ask the
server what was exported (see below).

What a job exported (feature `jobResults`), from your backend:

```js
const { exports } = await labels.jobResult(job.id)
// [{ id, at, file, pages, labels: [{ sku, layer, name, required, extra, fillers }] }]
```

Every export made from a job's screens is listed, including repeats of the same sheets; `id` never
changes, so use it to skip what you already recorded. Per label line the numbers are copies placed:
`required` of the required quantity, `extra` beyond it (`maxExtra`), `fillers` of an optional label.
`sku` is `null` for artwork without product layers. An export means a PDF was made, not that it was
printed. Headless `/v1/print` is not listed. Results are kept 90 days; an unknown id is a `404`.

One label as it prints (feature `preview`), variables showing the artwork's own sample text, untouched. The page
size is the artwork's own, ignoring a size override set in the library:

```js
const pdf = await labels.preview(artworkId, 'alma-rosa-110g')
```

Opening the library at a SKU (feature `skuSessions`):

```js
const { url } = await labels.openScreens({ sku: 'alma-rosa-110g' })   // up to 100 of A-Z a-z 0-9 _ . -
```

The screens open on the Library tab with the artwork holding that SKU selected. When none does,
they ask to "Add artwork for <sku>" and, after the upload, offer to connect one of its product
layers to the SKU.

A user who is not signed in to the host never gets a link; opening the plugin's address
directly shows "Open Label Layout from the application that provides it".

## The layer vocabulary

Artwork is one PDF per format, exported from Illustrator with **Create Acrobat Layers from
Top-Level Layers**, holding every product as a layer. Each layer is one of:

| Role | Which layers | Behaviour |
|---|---|---|
| **constant** | `visible`, `hidden` (fixed names; more may be added) | `visible` is always shown (required when a product is selected), `hidden` never |
| **variable** | layers *chosen* as variables | one line of live text; replaced by the job's value for that layer name; shown only when a value is given |
| caption | `<variable>-label` | belongs to that variable: shown exactly when the variable is |
| **product** | every other layer | shown only when it is the selected one: it stands for a **SKU** |

So in the Library tab an uploaded artwork lists every layer that is not a constant, with a
**variable** checkbox (enabled for layers that hold live text); the layers left unticked are the
products the host connects to SKUs. Nothing about variables is hard-coded:

- **Plugin settings → variable names** (`GET/PUT /v1/settings`, or the box at the top of the Library
  tab): new artwork starts with its layers of these names ticked. Defaults: `batch-date`, `batch-ref`.
  Changing the names never alters artwork already uploaded.
- **Per artwork:** tick or untick in the Library tab, or `PUT /v1/artwork/{id}/variables`. The artwork
  then reports `variableLayers` (and each layer's `role`), which is what the host reads to know
  what it has to fill in.
- **A job** gives `variables: { "<layer name>": "<text>" }`. A name the artwork has not chosen is
  refused with a sentence listing the ones it has; a variable not given stays hidden (a product that
  needs no date simply does not send one).

Rules for the artwork itself:

- The sample text of a variable layer must contain every character that will be printed (a PDF
  embeds only the characters that were used): `00/00/0000` for dates, `LOT 0123456789-` for lots.
  A missing character stops the job with a sentence naming it.
- Text stays left-aligned where the sample text starts; font, size and colour are the sample's.
- A layer stands for the SKU of the same name; map the exceptions with `setSkus` (or in the Library tab).
- New roles are new arms in `role()` and `hidden_for()` in `crates/pdf-tools/src/layers.rs`.

## Sheet settings from the host

Feature `presets`. A preset is the whole settings object saved under a name. One of them can be the
**default**: the screens start with it, and jobs that send neither `preset` nor `settings` use it.
Loading a preset in the screens makes it the default too. There is one default for the whole
plugin, shared by all users.

```js
const { presets, default: current } = await labels.presets()
const settings = await labels.preset('A4 sticker sheet')   // read, change what you need, save back
await labels.savePreset('A4 sticker sheet', { ...settings, bleed: 1 })
await labels.setDefaultPreset('A4 sticker sheet')          // null: the built-in settings
```

The first preset has to be saved from the screens (Settings → Presets) or sent as a complete
object; fields left out take their built-in values.

## Filling leftover space

Feature `fillers` (check `info().features`; `info().api` is unchanged, nothing old changed meaning).

| Field | Meaning |
|---|---|
| `labels[].optional` (default `false`) | a filler: `quantity` is its **cap**. It only takes space the required labels leave, never opens a page and never displaces a required label |
| `labels[].maxExtra` (default `0`, at most 1000) | required labels: extra copies that may fill leftover space. Ignored on optional labels |
| `fill` | `"off"`: no fillers or extra copies. `"priority"`: in job order, skipping one that does not fit and trying the next, so smaller labels fill gaps larger ones could not. `"bestFit"`: whatever covers the space best. Omitted: the preset or `settings` decide (the defaults behave like `priority`) |

A job must hold at least one label that is not optional. How many fillers got in is the printed
label count minus the required quantities (headless), or `fillers` in `onExported`. Among layouts
with the fewest sheets the engine prefers the one with the most filled area, so `priority` orders
the attempts within a layout; it does not guarantee the first filler gets the most copies.

## Private API reference (`Authorization: Bearer <key>`)

Errors are `400` with a plain sentence in the body, fit to show a user (`LabelLayoutError.message`).
The API is versioned in its path (`/v1`); `info().api` is bumped for breaking changes.

```
GET  /v1/info                                      → { name, version, api, features, vocabulary, settings }
GET  /v1/settings                                  → { variableNames }
PUT  /v1/settings                 {variableNames}  → { variableNames }   (what new artwork takes as variables)
GET  /v1/artwork                                   → { items: [artwork] }
POST /v1/artwork?name=Honey.pdf   body: the PDF    → artwork        (the same PDF again returns its entry)
PUT  /v1/artwork/{id}?name=...    body: a new PDF  → artwork        (new version; SKU names are kept)
PUT  /v1/artwork/{id}/skus        {"layer":"sku"}  → artwork
PUT  /v1/artwork/{id}/variables   ["batch-date"]   → artwork        (which layers are variables)
GET  /v1/presets                                   → { presets: [name], default }
GET|PUT|DELETE /v1/presets/{name}  settings (PUT)  → settings, { name } or {}
PUT  /v1/default-preset           {name | null}    → { default }
POST /v1/print                    job              → application/pdf (+ x-label-layout-pages, x-label-layout-labels)
POST /v1/jobs                     job              → { id, url }    one-time link that opens the job in the screens
POST /v1/sessions                 {sku}, optional  → { url }        one-time link that opens the screens
GET  /v1/jobs/{id}                                 → { id, createdAt, exports }   (404 when unknown)
GET  /v1/preview?artwork=<id>&sku=<sku>            → application/pdf, one label
```

```json
{ "labels": [ { "artwork": "<id>", "sku": "alma-rosa-110g", "quantity": 36,
                "variables": { "batch-date": "01/12/2027", "batch-ref": "LOT 261201-1" } } ],
  "preset": "A4 sticker sheet", "includeSummary": false, "fill": "priority" }
```

- `sku` (or `layer`, a product layer name) is required when the artwork holds several products.
  One label line per product and batch; the same artwork may appear many times.
- Sheet settings: `preset` names a settings preset saved in the screens (Settings → Save current
  settings); `settings` takes the full object instead; neither means the default preset, or the built-in settings.
- A job that cannot print everything required (a label too big, a missing character, an unknown SKU) is
  refused rather than printing short. The PDF has passed the same checks as one exported by hand.

## Security notes

- **Public vs private is structural.** Port 8091 is not in the image's published ports, the
  public router has no `/v1` routes, and every private call needs the key. Do not proxy 8091.
- Keep `LABEL_API_KEY` on the backend only (never in a page or a repository). Rotating it means
  changing `.env` on both sides.
- Docker publishes ports through its own firewall rules, which UFW does not filter: that is why
  compose binds `127.0.0.1`. Check the server with `sudo ss -tlnp`.
- The browser side never sends file paths it chose: every path is confined to the plugin's data
  folder, writes go to its own sub-folders, and state-changing requests need a header that
  other websites cannot make a browser send.
- Links are 192-bit random, work once, and last five minutes. The login cookie is `HttpOnly` and
  belongs to the plugin's host name (and path, when mounted at one).
- Same origin as the host means no isolation between them: see "Where to serve it".
- Fonts: artwork keeps its embedded fonts; nothing is installed on the server.

## Upgrading, data, backup

`docker compose pull && docker compose up -d` keeps the data volume. Back up with
`docker compose cp label-layout:/data ./label-backup`. Uploads and exports are kept until you
delete them (artwork until removed in the Library tab).

## Not included

Users and roles (the host's job), a print queue and history, deleting old uploads automatically,
and choosing the lot number or date, which the host supplies.
