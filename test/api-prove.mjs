// Prøver API-et ende til ende mot en tjener som kjører med falsk
// Kontakter og falsk Opper: innlogging, prosjekt, tre revisjoner, diff,
// bilder fra samme kamera, tilbakestilling, skillet mellom firmaer,
// forslag fra hugren (godta og forkast), forbruk og STEP med OCCT.
//
// Bruk:  node api-prove.mjs [http://127.0.0.1:18520]
// Miljø: KONTAKTER, OPPER (adressene til de falske), KREV_OCCT=1 når
//        OpenCascade-kontrollen skal være med (i containeren).

import fs from 'node:fs'
import http from 'node:http'
import { execFileSync } from 'node:child_process'
import assert from 'node:assert/strict'

const base = process.argv[2] || 'http://127.0.0.1:18520'
const kontakter = process.env.KONTAKTER || 'http://127.0.0.1:18521'
const opper = process.env.OPPER || 'http://127.0.0.1:18522'
const krevOcct = process.env.KREV_OCCT === '1'
const grunn = fs.readFileSync(new URL('./design.json', import.meta.url), 'utf8')

let ok = 0
async function prove(navn, f) {
  try {
    await f()
    ok++
    console.log(`  ok  ${navn}`)
  } catch (e) {
    console.log(`FEIL  ${navn}\n      ${String(e.stack || e).split('\n').slice(0, 6).join('\n      ')}`)
    process.exitCode = 1
  }
}

/** Et kall uten det `fetch` i Node legger på selv (`sec-fetch-mode: cors`), så prøven kan opptre som en side. */
function hent(url, { method = 'GET', headers = {}, body } = {}) {
  return new Promise((ja, nei) => {
    const req = http.request(url, { method, headers }, (res) => {
      const biter = []
      res.on('data', (b) => biter.push(b))
      res.on('end', () => {
        const buf = Buffer.concat(biter)
        ja({
          status: res.statusCode,
          headers: { get: (n) => [res.headers[n.toLowerCase()]].flat()[0] ?? null, getSetCookie: () => res.headers['set-cookie'] || [] },
          text: async () => buf.toString('utf8'),
          arrayBuffer: async () => buf,
        })
      })
    })
    req.on('error', nei)
    if (body !== undefined) req.write(body)
    req.end()
  })
}

/** En nettleser i det små: informasjonskapsler for tjeneren, og omdirigeringer for hånd. */
class Okt {
  kaker = new Map()
  async kall(sti, valg = {}) {
    const url = sti.startsWith('http') ? sti : base + sti
    const h = { ...(valg.headers || {}) }
    if (url.startsWith(base) && this.kaker.size) h.cookie = [...this.kaker].map(([k, v]) => `${k}=${v}`).join('; ')
    if (valg.json !== undefined) {
      h['content-type'] = 'application/json'
      h.origin ??= base
      valg = { ...valg, method: valg.method || 'POST', body: JSON.stringify(valg.json) }
    }
    const r = await hent(url, { method: valg.method, headers: h, body: valg.body })
    if (url.startsWith(base)) {
      for (const k of r.headers.getSetCookie()) {
        const [par] = k.split(';')
        const [n, v] = par.split('=')
        if (v) this.kaker.set(n, v)
        else this.kaker.delete(n)
      }
    }
    return r
  }
  /** Følger omdirigeringene gjennom innloggingen, som en nettleser som åpner siden. */
  async aapne(sti = '/') {
    let r = await this.kall(sti, { headers: { accept: 'text/html', 'sec-fetch-mode': 'navigate' } })
    for (let i = 0; i < 10 && r.status >= 300 && r.status < 400; i++) {
      const neste = new URL(r.headers.get('location'), base).toString()
      r = await this.kall(neste, { headers: { accept: 'text/html', 'sec-fetch-mode': 'navigate' } })
    }
    return r
  }
  async json(sti, valg) {
    const r = await this.kall(sti, valg)
    const t = await r.text()
    let d
    try {
      d = JSON.parse(t)
    } catch {
      d = { tekst: t }
    }
    return { status: r.status, d }
  }
}

async function som(hvem) {
  await fetch(`${kontakter}/prove/person?hvem=${hvem || ''}`)
  const o = new Okt()
  const r = await o.aapne('/')
  return { o, r }
}

const med = (design, fra, til) => {
  assert.ok(design.includes(fra), `fant ikke ${fra}`)
  return design.replace(fra, til)
}

async function ventPaa(o, pid, fid) {
  for (let i = 0; i < 120; i++) {
    const { d } = await o.json(`/api/prosjekter/${pid}/forslag/${fid}`)
    if (!['venter', 'arbeider'].includes(d.forslag.status)) return d
    await new Promise((r) => setTimeout(r, 250))
  }
  throw new Error('hugren ble ikke ferdig')
}

console.log(`Prøver ${base}`)
let kari, pid, r1, r2, r3, r4
const d1 = grunn
const d2 = med(d1, '"expr": "60 mm"', '"expr": "80 mm"')
const d3 = med(d2, '"expr": "10 mm"', '"expr": "12 mm"')

await prove('uten økt: API svarer 401, og siden sender til Kontakter', async () => {
  const o = new Okt()
  assert.equal((await o.kall('/api/meg')).status, 401)
  const r = await o.kall('/', { headers: { accept: 'text/html', 'sec-fetch-mode': 'navigate' } })
  assert.equal(r.status, 303)
  const til = new URL(r.headers.get('location'))
  assert.equal(til.origin, kontakter)
  assert.equal(til.searchParams.get('code_challenge_method'), 'S256')
  assert.equal(til.searchParams.get('client_id'), 'cadifai-solidcraft')
  assert.equal((await o.kall('/sc/0.76.0/index.html')).status, 401)
})

await prove('innlogging gjennom Kontakter med kode og PKCE', async () => {
  const { o, r } = await som('kari')
  assert.equal(r.status, 200)
  kari = o
  const { status, d } = await o.json('/api/meg')
  assert.equal(status, 200)
  assert.equal(d.person.navn, 'Kari Fjord')
  assert.equal(d.firma.id, 3)
  assert.equal(d.solidcraft.versjon, '0.76.0')
  assert.ok(d.hugr.klar)
  assert.ok(!JSON.stringify(d).includes('example.no'), 'e-post skal ikke følge med')
})

await prove('WASM-pakken: pinnet utgave, Brotli og immutable', async () => {
  const side = await kari.kall('/sc/0.76.0/index.html?embed=editor')
  assert.equal(side.status, 200)
  assert.equal(side.headers.get('cache-control'), 'no-cache')
  const wasm = (await side.text()).match(/solidcraft-web-[0-9a-f]+_bg\.wasm/)?.[0]
  assert.ok(wasm, 'fant ikke WASM-fila i index.html')
  const br = await kari.kall(`/sc/0.76.0/${wasm}`, { method: 'HEAD', headers: { 'accept-encoding': 'gzip, deflate, br' } })
  assert.equal(br.status, 200)
  assert.equal(br.headers.get('content-type'), 'application/wasm')
  assert.equal(br.headers.get('cache-control'), 'public, max-age=31536000, immutable')
  // Uten Brotli i imaget (KREV_OCCT er ikke satt på verten) sendes fila som den er.
  if (krevOcct) {
    assert.equal(br.headers.get('content-encoding'), 'br')
    assert.ok(Number(br.headers.get('content-length')) < 100e6, `WASM-pakken er ${br.headers.get('content-length')} byte med Brotli`)
  }
  const uten = await kari.kall(`/sc/0.76.0/${wasm}`, { method: 'HEAD' })
  assert.equal(uten.headers.get('content-encoding'), null)
  assert.equal((await kari.kall('/sc/0.75.0/index.html')).status, 404)
})

await prove('uten rettigheten: 403', async () => {
  const { o, r } = await som('gjest')
  assert.equal(r.status, 403)
  assert.match(await r.text(), /har ikke tilgang/)
  assert.equal((await o.kall('/api/prosjekter')).status, 403)
  await fetch(`${kontakter}/prove/person?hvem=kari`)
})

await prove('nytt prosjekt får sitt eget repo, uten revisjoner', async () => {
  const { status, d } = await kari.json('/api/prosjekter', { json: { navn: '  Brakett   for føring ' } })
  assert.equal(status, 200)
  pid = d.prosjekt.id
  assert.equal(d.prosjekt.navn, 'Brakett for føring')
  assert.equal(d.hode, null)
  assert.deepEqual((await kari.json(`/api/prosjekter/${pid}/revisjoner`)).d.revisjoner, [])
  assert.equal((await kari.json('/api/prosjekter', { json: { navn: '' } })).status, 400)
})

await prove('tre lagringer blir tre commits med personen som forfatter', async () => {
  const l1 = await kari.json(`/api/prosjekter/${pid}/lagre`, { json: { tekst: d1, melding: 'Plate 60 × 40 × 10', forelder: null } })
  assert.equal(l1.status, 200, JSON.stringify(l1.d))
  r1 = l1.d.revisjon
  r2 = (await kari.json(`/api/prosjekter/${pid}/lagre`, { json: { tekst: d2, melding: 'Lengde 80', forelder: r1 } })).d.revisjon
  r3 = (await kari.json(`/api/prosjekter/${pid}/lagre`, { json: { tekst: d3, melding: '', forelder: r2 } })).d.revisjon
  const { d } = await kari.json(`/api/prosjekter/${pid}/revisjoner`)
  assert.equal(d.hode, r3)
  assert.deepEqual(d.revisjoner.map((r) => r.id), [r3, r2, r1])
  assert.deepEqual(d.revisjoner.map((r) => r.melding), ['Lagret', 'Lengde 80', 'Plate 60 × 40 × 10'])
  assert.ok(d.revisjoner.every((r) => r.forfatter === 'Kari Fjord' && !r.hugr))
  assert.deepEqual(d.revisjoner[0].foreldre, [r2])
})

await prove('samme innhold gir ingen ny revisjon, og gammel forelder gir 409', async () => {
  const lik = await kari.json(`/api/prosjekter/${pid}/lagre`, { json: { tekst: d3, forelder: r3 } })
  assert.equal(lik.d.uendret, true)
  assert.equal(lik.d.revisjon, r3)
  const gammel = await kari.json(`/api/prosjekter/${pid}/lagre`, { json: { tekst: d1, forelder: r1 } })
  assert.equal(gammel.status, 409)
  assert.equal(gammel.d.hode, r3)
  assert.equal((await kari.json(`/api/prosjekter/${pid}/lagre`, { json: { tekst: 'ikke json', forelder: r3 } })).status, 400)
  assert.equal((await kari.json(`/api/prosjekter/${pid}/lagre`, { json: { tekst: '{"a":1}', forelder: r3 } })).status, 400)
})

await prove('åpne en revisjon gir designet slik det ble lagret', async () => {
  const r = await kari.kall(`/api/prosjekter/${pid}/revisjoner/${r1}/design`)
  assert.equal(await r.text(), d1)
  assert.equal((await kari.kall(`/api/prosjekter/${pid}/revisjoner/${'0'.repeat(40)}/design`)).status, 404)
  assert.equal((await kari.kall(`/api/prosjekter/${pid}/revisjoner/main/design`)).status, 404)
})

await prove('tekstdiff: endringene i ord, linjediffen og målene', async () => {
  const { status, d } = await kari.json(`/api/prosjekter/${pid}/diff?fra=${r1}&til=${r3}`)
  assert.equal(status, 200)
  const p = Object.fromEntries(d.endringer.filter((e) => e.slag === 'parameter').map((e) => [e.navn, e]))
  assert.equal(p.lengde.fra, '60 mm')
  assert.equal(p.lengde.til, '80 mm')
  assert.equal(p.hoyde.til, '12 mm')
  assert.match(d.tekstdiff, /^-\s+"expr": "60 mm",$/m)
  assert.match(d.tekstdiff, /^\+\s+"expr": "80 mm",$/m)
  assert.equal(d.maal.fra.volum_mm3, 24000)
  assert.equal(d.maal.til.volum_mm3, 38400)
  assert.deepEqual(d.maal.til.grenser.storrelse, [80, 40, 12])
})

await prove('visuell diff: to bilder fra samme kamera', async () => {
  const a = await kari.kall(`/api/prosjekter/${pid}/bilde/${r1}?mot=${r3}`)
  const b = await kari.kall(`/api/prosjekter/${pid}/bilde/${r3}?mot=${r1}`)
  assert.equal(a.status, 200)
  assert.equal(a.headers.get('content-type'), 'image/png')
  const [pa, pb] = [Buffer.from(await a.arrayBuffer()), Buffer.from(await b.arrayBuffer())]
  assert.equal(pa.subarray(1, 4).toString(), 'PNG')
  assert.equal(pa.readUInt32BE(16), 640)
  assert.ok(!pa.equals(pb), 'bildene skal være ulike')
  const igjen = Buffer.from(await (await kari.kall(`/api/prosjekter/${pid}/bilde/${r1}?mot=${r3}`)).arrayBuffer())
  assert.ok(pa.equals(igjen), 'bildet gjemmes')
  assert.equal((await kari.kall(`/api/prosjekter/${pid}/bilde/${r1}?visning=top&b=320`)).status, 200)
})

await prove('tilbakestilling er en ny commit, og historikken står', async () => {
  const { status, d } = await kari.json(`/api/prosjekter/${pid}/tilbakestill`, { json: { revisjon: r1 } })
  assert.equal(status, 200)
  r4 = d.revisjon
  assert.notEqual(r4, r1)
  assert.equal(await (await kari.kall(`/api/prosjekter/${pid}/revisjoner/${r4}/design`)).text(), d1)
  const liste = (await kari.json(`/api/prosjekter/${pid}/revisjoner`)).d.revisjoner
  assert.deepEqual(liste.map((r) => r.id), [r4, r3, r2, r1])
  assert.match(liste[0].melding, new RegExp(`^Tilbakestilt til ${r1.slice(0, 8)}: Plate`))
  assert.equal((await kari.json(`/api/prosjekter/${pid}/tilbakestill`, { json: { revisjon: r1 } })).d.uendret, true)
})

await prove('et annet firma ser ikke prosjektet', async () => {
  const { o } = await som('ola')
  assert.equal((await o.json('/api/meg')).d.firma.id, 7)
  assert.deepEqual((await o.json('/api/prosjekter')).d.prosjekter, [])
  for (const sti of [``, `/revisjoner`, `/revisjoner/${r1}/design`, `/diff?fra=${r1}&til=${r2}`, `/bilde/${r1}`, `/forslag`, `/eksporter`]) {
    assert.equal((await o.kall(`/api/prosjekter/${pid}${sti}`)).status, 404, sti)
  }
  assert.equal((await o.json(`/api/prosjekter/${pid}/lagre`, { json: { tekst: d1, forelder: r4 } })).status, 404)
  assert.equal((await o.json(`/api/prosjekter/${pid}/forslag`, { json: { oppdrag: 'Lag en variant' } })).status, 404)
  // Kari er logget ut hos Kontakter (en annen logget inn): økten hennes går ut ved neste sjekk.
  const { o: ny } = await som('kari')
  kari = ny
})

await prove('person med to firmaer velger firma, og ser bare det valgte', async () => {
  const { o } = await som('flere')
  assert.equal((await o.json('/api/meg')).d.firmaer.length, 2)
  assert.equal((await o.json('/api/prosjekter')).d.prosjekter.length, 1)
  assert.equal((await o.json('/api/firma', { json: { id: 7 } })).status, 200)
  assert.equal((await o.json('/api/meg')).d.firma.id, 7)
  assert.deepEqual((await o.json('/api/prosjekter')).d.prosjekter, [])
  assert.equal((await o.json('/api/firma', { json: { id: 99 } })).status, 403)
  const { o: ny } = await som('kari')
  kari = ny
})

await prove('kall som endrer noe, slipper ikke inn fra andre sider', async () => {
  const r = await kari.json('/api/prosjekter', { json: { navn: 'Fra en fremmed side' }, headers: { origin: 'https://ond.example' } })
  assert.equal(r.status, 403)
})

await prove('MCP-tjeneren er bare for hugren: uten nøkkelen til en jobb, 401', async () => {
  // Innenfra containeren, der hugren er.
  const inne = (sti, metode, ...h) =>
    execFileSync('docker', ['exec', process.env.CONTAINER || 'cadifai-solidcraft-prove', 'curl', '-s', '-o', '/dev/null', '-w', '%{http_code}', '-H', 'content-type: application/json', ...h.flatMap((x) => ['-H', x]), '-d', JSON.stringify({ jsonrpc: '2.0', id: 1, method: metode, params: { name: 'les_design' } }), `http://127.0.0.1:18520${sti}`], { encoding: 'utf8' })
  assert.equal(inne('/mcp', 'tools/list'), '401')
  assert.equal(inne('/mcp', 'tools/call', 'authorization: Bearer gjett'), '401')
  assert.equal(inne('/mcp/gjett/cadifai', 'tools/list'), '401')
  assert.equal(inne('/intern/opper/gjett/chat/completions', 'x'), '401')
  // Utenfra når ingen dem, heller ikke en som er logget inn.
  for (const sti of ['/mcp', '/mcp/gjett/cadifai', '/intern/opper/gjett/chat/completions']) assert.equal((await kari.json(sti, { json: {} })).status, 403, sti)
})

let f1
await prove('hugren lager en variant: arbeidstre, MCP-verktøy, Opper, gren', async () => {
  const start = await kari.json(`/api/prosjekter/${pid}/forslag`, { json: { oppdrag: 'Lag en variant som er dobbelt så lang.' } })
  assert.equal(start.status, 200, JSON.stringify(start.d))
  assert.equal(start.d.forslag.status, 'venter')
  // Én jobb om gangen per prosjekt.
  assert.equal((await kari.json(`/api/prosjekter/${pid}/forslag`, { json: { oppdrag: 'En til samtidig' } })).status, 409)
  const d = await ventPaa(kari, pid, start.d.forslag.id)
  f1 = d.forslag
  assert.equal(f1.status, 'klart', JSON.stringify(f1))
  assert.equal(f1.tittel, 'Dobbel lengde')
  assert.deepEqual(f1.steg.filter((s) => s.slag === 'verktoy').map((s) => s.navn), ['les_design', 'lag_variant', 'bilde', 'eksporter_step'])
  assert.ok(f1.steg.every((s) => s.ok !== false))
  assert.match(f1.svar, /Dobbel lengde/)
  assert.match(f1.svar, /Bildet er kontrollert/, 'hugren skal ha sett bildet')
  assert.equal(d.revisjoner.length, 1)
  assert.ok(d.revisjoner[0].hugr)
  assert.match(d.revisjoner[0].melding, /^Variant «Dobbel lengde»: lengde: 60 mm → 120 mm$/)
  assert.equal(d.hovedgren, r4)
  // main er urørt til kunden godtar.
  assert.equal((await kari.json(`/api/prosjekter/${pid}/revisjoner`)).d.hode, r4)
  const diff = (await kari.json(`/api/prosjekter/${pid}/diff?fra=${r4}&til=${f1.hode}`)).d
  assert.deepEqual(diff.endringer.map((e) => [e.navn, e.fra, e.til]), [['lengde', '60 mm', '120 mm']])
  assert.equal(diff.maal.til.volum_mm3, 48000)
  // Navnet på designet er ikke endret av solidcraft-cli.
  assert.ok(!/^[+-].*"name"/m.test(diff.tekstdiff), diff.tekstdiff)
  assert.equal(diff.tekstdiff.split('\n').filter((l) => /^[+-] /.test(l)).length, 2, diff.tekstdiff)
})

await prove('kallene til Opper er merket med firma og prosjekt, og loggført', async () => {
  const kall = await (await fetch(`${opper}/prove/kall`)).json()
  assert.ok(kall.length >= 5)
  for (const k of kall) {
    assert.equal(k.merker, `tjeneste:cadifai-solidcraft, firma:3, prosjekt:${pid}`)
    assert.ok(k.nokkel && k.system)
    assert.equal(k.modell, 'prove/manus')
    assert.deepEqual(k.verktoy, ['les_design', 'endre_parameter', 'lag_variant', 'bilde', 'eksporter_step'])
  }
  const { d } = await kari.json('/api/forbruk')
  assert.equal(d.jobber[0].forslag_id, f1.id)
  assert.equal(d.jobber[0].kall, 5)
  assert.equal(d.jobber[0].inn_tokens, 6000)
  assert.ok(Math.abs(d.jobber[0].kostnad_usd - 0.021) < 1e-9)
  assert.equal(d.maaneder[0].kall, 5)
  assert.equal(d.tokens_brukt, 6400)
})

await prove('STEP fra forslaget er kontrollert med OpenCascade', async () => {
  const d = (await kari.json(`/api/prosjekter/${pid}/forslag/${f1.id}`)).d
  assert.equal(d.eksporter.length, 1)
  const e = d.eksporter[0]
  assert.equal(e.revisjon, f1.hode)
  if (krevOcct) {
    assert.equal(e.produksjonsklar, true, JSON.stringify(e.kontroll))
    assert.equal(e.kontroll.occt.solider, 1)
    assert.equal(e.kontroll.occt.aapne_skall, 0)
    assert.ok(Math.abs(e.kontroll.occt.volum_mm3 - 48000) < 1)
  } else {
    assert.equal(e.produksjonsklar, false)
  }
  const fil = await kari.kall(`/api/prosjekter/${pid}/eksporter/${e.id}/fil`)
  assert.equal(fil.status, 200)
  assert.match(fil.headers.get('content-disposition'), /Brakett-for-foering-[0-9a-f]{8}\.step/)
  assert.match(await fil.text(), /^ISO-10303-21;/)
})

let r5
await prove('godta fletter forslaget inn i main, med kunden som forfatter', async () => {
  const { status, d } = await kari.json(`/api/prosjekter/${pid}/forslag/${f1.id}/godta`, { json: {} })
  assert.equal(status, 200, JSON.stringify(d))
  r5 = d.revisjon
  const liste = (await kari.json(`/api/prosjekter/${pid}/revisjoner`)).d.revisjoner
  assert.equal(liste[0].id, r5)
  assert.deepEqual(liste[0].foreldre, [r4, f1.hode])
  assert.ok(liste[0].fletting)
  assert.equal(liste[0].forfatter, 'Kari Fjord')
  assert.match(liste[0].melding, /^Godtatt forslag: Dobbel lengde$/)
  assert.match(await (await kari.kall(`/api/prosjekter/${pid}/revisjoner/${r5}/design`)).text(), /"expr": "120 mm"/)
  assert.equal((await kari.json(`/api/prosjekter/${pid}/forslag/${f1.id}`)).d.forslag.status, 'godtatt')
  assert.equal((await kari.json(`/api/prosjekter/${pid}/forslag/${f1.id}/godta`, { json: {} })).status, 409)
})

await prove('hugren får feil fra et verktøy, retter opp, og kunden forkaster', async () => {
  const start = await kari.json(`/api/prosjekter/${pid}/forslag`, { json: { oppdrag: 'Prøv en ugyldig parameter først.' } })
  const d = await ventPaa(kari, pid, start.d.forslag.id)
  assert.equal(d.forslag.status, 'klart')
  const feilet = d.forslag.steg.find((s) => s.navn === 'endre_parameter')
  assert.equal(feilet.ok, false)
  assert.match(JSON.stringify(feilet.resultat), /ingen parameter som heter «finnes_ikke»/)
  const { status } = await kari.json(`/api/prosjekter/${pid}/forslag/${d.forslag.id}/forkast`, { json: {} })
  assert.equal(status, 200)
  assert.equal((await kari.json(`/api/prosjekter/${pid}/forslag/${d.forslag.id}`)).d.forslag.status, 'forkastet')
  assert.equal((await kari.json(`/api/prosjekter/${pid}/revisjoner`)).d.hode, r5)
  assert.equal((await kari.json(`/api/prosjekter/${pid}/forslag/${d.forslag.id}/godta`, { json: {} })).status, 409)
})

await prove('et svar uten endringer er ikke et forslag som kan godtas', async () => {
  const start = await kari.json(`/api/prosjekter/${pid}/forslag`, { json: { oppdrag: 'Gi meg bare svar, ingen endring.' } })
  const d = await ventPaa(kari, pid, start.d.forslag.id)
  assert.equal(d.forslag.status, 'uten_endring')
  assert.match(d.forslag.svar, /Ingenting er endret/)
  assert.equal((await kari.json(`/api/prosjekter/${pid}/forslag/${d.forslag.id}/godta`, { json: {} })).status, 409)
})

await prove('Opper som svarer 500, prøves på nytt', async () => {
  const start = await kari.json(`/api/prosjekter/${pid}/forslag`, { json: { oppdrag: 'Feil 500 først, bare svar etterpå.' } })
  const d = await ventPaa(kari, pid, start.d.forslag.id)
  assert.equal(d.forslag.status, 'uten_endring', JSON.stringify(d.forslag))
})

await prove('forslag som kolliderer med en nyere lagring, kan ikke godtas', async () => {
  const start = await kari.json(`/api/prosjekter/${pid}/forslag`, { json: { oppdrag: 'Doble lengden en gang til.' } })
  const d = await ventPaa(kari, pid, start.d.forslag.id)
  assert.equal(d.forslag.status, 'klart')
  const hode = (await kari.json(`/api/prosjekter/${pid}`)).d.hode
  const naa = await (await kari.kall(`/api/prosjekter/${pid}/revisjoner/${hode}/design`)).text()
  const l = await kari.json(`/api/prosjekter/${pid}/lagre`, { json: { tekst: med(naa, '"expr": "120 mm"', '"expr": "70 mm"'), melding: 'Lengde 70', forelder: hode } })
  assert.equal(l.status, 200)
  const etter = (await kari.json(`/api/prosjekter/${pid}/forslag/${d.forslag.id}`)).d
  assert.equal(etter.hovedgren_flyttet, true)
  const g = await kari.json(`/api/prosjekter/${pid}/forslag/${d.forslag.id}/godta`, { json: {} })
  assert.equal(g.status, 409)
  assert.match(g.d.feil, /endret siden forslaget ble laget/)
  assert.equal((await kari.json(`/api/prosjekter/${pid}/forslag/${d.forslag.id}/forkast`, { json: {} })).status, 200)
})

await prove('STEP-eksport av en revisjon fra flaten', async () => {
  const hode = (await kari.json(`/api/prosjekter/${pid}`)).d.hode
  const { status, d } = await kari.json(`/api/prosjekter/${pid}/revisjoner/${hode}/step`, { json: {} })
  assert.equal(status, 200, JSON.stringify(d))
  assert.equal(d.eksport.laget_av_navn, 'Kari Fjord')
  assert.equal(d.eksport.produksjonsklar, krevOcct)
  if (krevOcct) assert.equal(d.eksport.kontroll.volumavvik_prosent < 0.001, true)
  assert.ok((await kari.json(`/api/prosjekter/${pid}/eksporter`)).d.eksporter.length >= 2)
})

await prove('prosjektet kan få nytt navn og tas ut av lista', async () => {
  assert.equal((await kari.json(`/api/prosjekter/${pid}`, { method: 'PATCH', json: { navn: 'Brakett B' } })).d.prosjekt.navn, 'Brakett B')
  const nytt = (await kari.json('/api/prosjekter', { json: { navn: 'Skal bort' } })).d.prosjekt.id
  assert.equal((await kari.json(`/api/prosjekter/${nytt}`, { method: 'DELETE', headers: { origin: base } })).status, 200)
  assert.equal((await kari.kall(`/api/prosjekter/${nytt}`)).status, 404)
  assert.deepEqual((await kari.json('/api/prosjekter')).d.prosjekter.map((p) => p.navn), ['Brakett B'])
})

await prove('utlogging går gjennom Kontakter og avslutter økten', async () => {
  const r = await kari.kall('/oidc/logg-ut')
  assert.equal(r.status, 303)
  assert.match(r.headers.get('location'), /\/oidc\/logout\?client_id=cadifai-solidcraft&post_logout_redirect_uri=/)
  assert.equal((await kari.kall('/api/meg')).status, 401)
})

console.log(process.exitCode ? '\nNoe feilet.' : `\nAlle ${ok} prøvene er bestått.`)
// Til prøven i nettleseren, som fortsetter i samme prosjekt.
if (process.env.SKRIV_PROSJEKT) fs.writeFileSync(process.env.SKRIV_PROSJEKT, pid || '')
