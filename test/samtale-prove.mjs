// Prøver en hel samtale med agentene i headless Chrome, gjennom Zoo Code,
// verktøyene og broen til editoren, mot falsk Kontakter og falsk Opper.
// Løpet er TEST-punktet i etappe 2: Kari ber om at platen knekkes til en
// L, Dirigent gir oppgaven til Plate, Plate spør om K-faktoren, knekken
// kommer i editoren, Kari angrer og gjør om, og lagrer. Nina i samme
// firma leser samtalen. Ola i et annet firma gjør det ikke.
//
// Bruk:  node samtale-prove.mjs [http://127.0.0.1:18520]
// Miljø: KONTAKTER, OPPER, CHROME, BILDER som i flate-prove.mjs.

import fs from 'node:fs'
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import puppeteer from 'puppeteer-core'

const base = process.argv[2] || 'http://127.0.0.1:18520'
const kontakter = process.env.KONTAKTER || 'http://127.0.0.1:18521'
const opper = process.env.OPPER || 'http://127.0.0.1:18522'
const bilder = process.env.BILDER || '/tmp/cadifai-samtale-prove'
fs.mkdirSync(bilder, { recursive: true })
const plate = fs.readFileSync(new URL('./knekk/plate.json', import.meta.url), 'utf8')

const nettleser = await puppeteer.launch({
  executablePath: process.env.CHROME || '/usr/bin/google-chrome',
  headless: 'new',
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-gl=angle', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--window-size=1600,950'],
})
const feil = []
const sov = (ms) => new Promise((r) => setTimeout(r, ms))

async function nySide() {
  const k = await nettleser.createBrowserContext()
  const s = await k.newPage()
  await s.setViewport({ width: 1600, height: 950 })
  s.on('pageerror', (e) => feil.push(`pageerror: ${String(e).slice(0, 300)}`))
  return s
}
let side = await nySide()

let ok = 0
let antall = 0
let nr = 0
const bilde = (navn) => side.screenshot({ path: `${bilder}/${String(++nr).padStart(2, '0')}-samtale-${navn}.png` }).catch(() => {})
async function prove(navn, f) {
  antall++
  const start = Date.now()
  try {
    await f()
    ok++
    console.log(`  ok  ${navn} (${Date.now() - start} ms)`)
  } catch (e) {
    console.log(`FEIL  ${navn}\n      ${String(e.stack || e).split('\n').slice(0, 5).join('\n      ')}`)
    process.exitCode = 1
    await bilde(`feil-${antall}`)
  }
}

const person = (hvem) => fetch(`${kontakter}/prove/person?hvem=${hvem}&behold=1`)
const tekst = (t, frist = 20000) => side.waitForFunction((t) => document.body.innerText.toLowerCase().includes(t.toLowerCase()), { timeout: frist, polling: 100 }, t)
const klikk = (t, rot = 'body') =>
  side.waitForFunction(
    (t, rot) => {
      const e = [...document.querySelectorAll(`${rot} button, ${rot} a`)].filter((e) => e.offsetParent !== null && !e.disabled && (e.textContent.replace(/\s+/g, ' ').trim() === t || e.getAttribute('aria-label') === t)).at(-1)
      e?.click()
      return !!e
    },
    { timeout: 15000, polling: 100 },
    t,
    rot,
  )
const api = (sti, json, method) =>
  side.evaluate(
    async (sti, json, method) => {
      const r = await fetch(sti, json === undefined ? { method: method || 'GET' } : { method: method || 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(json) })
      return { status: r.status, d: await r.json().catch(() => null) }
    },
    sti,
    json,
    method,
  )

const ramme = () => side.frames().find((f) => f.url().includes('/sc/'))
const klar = () => side.waitForFunction(() => !document.querySelector('.teppe'), { timeout: 240000, polling: 250 })
const volum = async () => Math.round((await ramme().evaluate(() => window.solidcraft.inspect({ measure: true }))).bodies.reduce((s, b) => s + (b.volume_mm3 ?? 0), 0) * 10) / 10
async function ventVolum(v, frist = 60000) {
  const slutt = Date.now() + frist
  let naa
  while (Date.now() < slutt) {
    naa = await volum()
    if (Math.abs(naa - v) < 0.5) return
    await sov(300)
  }
  throw new Error(`volumet er ${naa}, ventet ${v}`)
}

/** Rammen til Zoo Code, inne i code-server. */
async function zoo(frist = 90000) {
  const slutt = Date.now() + frist
  while (Date.now() < slutt) {
    for (const f of side.frames()) {
      if (await f.$('.chat-text-area textarea').catch(() => null)) return f
    }
    await sov(300)
  }
  throw new Error(`fant ikke skrivefeltet til Zoo Code. Rammene: ${side.frames().map((f) => f.url().slice(0, 120)).join(' | ')}`)
}
async function iZoo(t, frist = 60000) {
  const slutt = Date.now() + frist
  let sist = ''
  while (Date.now() < slutt) {
    const f = await zoo().catch(() => null)
    sist = (await f?.evaluate(() => document.body.innerText).catch(() => '')) || ''
    if (sist.includes(t)) return f
    await sov(300)
  }
  throw new Error(`fant ikke «${t}» i samtalen. Der står: ${sist.slice(-700)}`)
}
async function skriv(t) {
  const f = await zoo()
  const felt = await f.$('.chat-text-area textarea')
  await felt.click()
  await felt.type(t)
  await side.keyboard.press('Enter')
}

let pid = ''
await prove('Kari åpner et prosjekt med en plate, og samtalen står til venstre', async () => {
  await person('kari')
  await side.goto(base + '/', { waitUntil: 'networkidle0' })
  await tekst('Prosjekter')
  pid = (await api('/api/prosjekter', { navn: 'Plate som bør slettes' })).d.prosjekt?.id
  if (!pid) pid = (await api('/api/prosjekter')).d.prosjekter[0].id
  assert.equal((await api(`/api/prosjekter/${pid}/lagre`, { tekst: plate, melding: 'Plate', forelder: null })).status, 200)
  await side.goto(`${base}/#/p/${pid}`)
  await side.reload()
  await klar()
  await ventVolum(5040)
  const f = await zoo()
  const mål = await side.evaluate(() => {
    const b = (s) => {
      const { left, right, width } = document.querySelector(s).getBoundingClientRect()
      return { left, right, width }
    }
    return { samtale: b('.samtalekolonne'), editor: b('.editor'), hele: innerWidth }
  })
  assert.ok(mål.samtale.right <= mål.editor.left + 1, 'samtalen står til venstre for editoren')
  assert.ok(Math.abs(mål.samtale.width / mål.hele - 0.3) < 0.02, `samtalen er ${Math.round((mål.samtale.width / mål.hele) * 100)} % av bredden`)
  await f.waitForSelector('#cadifai-agenter button.valgt', { timeout: 20000 })
  const knapper = await f.$$eval('#cadifai-agenter button', (k) => k.map((x) => x.textContent))
  assert.deepEqual(knapper, ['Dirigent', 'Modellering', 'Endring', 'Plate', 'Samling', 'Kontroll', 'Variant', 'Produksjon'])
  assert.equal(await f.$eval('#cadifai-agenter button.valgt', (k) => k.textContent), 'Dirigent')
  await sov(6000)
  await bilde('aapen')
})

await prove('ingenting i samtalen bruker KODE15-profilen', async () => {
  const f = await zoo()
  const css = await f.evaluate(() => [...document.styleSheets].flatMap((s) => { try { return [...s.cssRules].map((r) => r.cssText) } catch { return [] } }).join('\n'))
  assert.ok(!css.includes('--k15-'))
  const farge = await f.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--vscode-button-background').trim().toLowerCase())
  assert.equal(farge, '#f05025')
})

await prove('oppdraget går til Dirigent, videre til Plate, og Plate spør kunden', async () => {
  await skriv('Knekk platen til en L.')
  await iZoo('Hvilken K-faktor bruker verkstedet?', 90000)
  assert.equal(await volum(), 5040, 'ingenting er endret før kunden har svart')
  await bilde('spoersmaal')
})

await prove('kunden svarer, og knekken kommer i editoren', async () => {
  const f = await zoo()
  const traff = await f.evaluate(() => {
    const b = [...document.querySelectorAll('button')].find((b) => b.textContent.includes('Bruk 0,44'))
    b?.click()
    return !!b
  })
  assert.ok(traff, 'forslaget til svar er en knapp')
  await ventVolum(7147.2)
  await iZoo('Trykk Lagre når du er fornøyd', 90000)
  await tekst('Ulagrede endringer')
  await bilde('knekt')
})

await prove('hele kallet fra agenten angres samlet, og kan gjøres om', async () => {
  await klikk('Angre agentens siste endring')
  await ventVolum(5040)
  await side.waitForFunction(() => !document.querySelector('[data-test=angre-agent]'), { timeout: 10000 })
  for (let i = 0; i < 4; i++) await ramme().evaluate(() => window.solidcraft.execute('edit.redo', {}))
  await ventVolum(7147.2)
})

await prove('«Lagre» er kundens knapp: revisjonen er Karis', async () => {
  assert.equal((await api(`/api/prosjekter/${pid}/revisjoner`)).d.revisjoner.length, 1, 'agenten har ikke lagret')
  await klikk('Lagre')
  await tekst('Lagret som revisjon')
  const r = (await api(`/api/prosjekter/${pid}/revisjoner`)).d.revisjoner
  assert.equal(r.length, 2)
  assert.match(JSON.stringify(r[0]), /Kari Fjord/)
})

await prove('agentene fikk bare MCP-verktøy, hver sin tjener, og forbruket er bedt om', async () => {
  const kall = (await (await fetch(`${opper}/prove/kall`)).json()).filter((k) => k.strom && k.verktoy.length)
  assert.ok(kall.length >= 6, `${kall.length} kall`)
  assert.ok(kall.some((k) => k.agent === 'Plate') && kall.some((k) => k.agent === 'Dirigent'))
  const egne = ['ask_followup_question', 'attempt_completion', 'new_task', 'switch_mode', 'update_todo_list', 'skill', 'run_slash_command']
  for (const k of kall) {
    assert.ok(k.nokkel && k.bruk)
    assert.equal(k.merker, `tjeneste:cadifai-solidcraft, firma:3, prosjekt:${pid}`)
    const andre = k.verktoy.filter((v) => !/^mcp/.test(v) && !egne.includes(v))
    assert.deepEqual(andre, [], `${k.agent} har verktøy ut over MCP`)
    const endrer = k.verktoy.some((v) => /batch|set_parameter|undo|redo/.test(v))
    assert.equal(endrer, k.agent === 'Plate', `${k.agent}: ${k.verktoy.join(' ')}`)
  }
})

let sid = ''
await prove('samtalen står i lista, med tokens og kostnad på samtalen og firmaet', async () => {
  await klikk('Samtaler')
  await side.waitForSelector('[data-test=samtaleliste] li.vises', { timeout: 15000 })
  const l = (await api(`/api/prosjekter/${pid}/samtaler`)).d.samtaler
  assert.equal(l.length, 1, 'deloppgaven er ikke en egen samtale')
  assert.ok(l[0].min && l[0].vises && l[0].tokens >= 6000 && l[0].kostnad_usd > 0, JSON.stringify(l[0]))
  sid = l[0].id
  await bilde('liste')
  assert.ok((await api('/api/forbruk')).d.tokens_brukt >= l[0].tokens)
  await klikk('Samtaler')
})

await prove('tastene i editoren går til editoren mens samtalen er åpen', async () => {
  const e = await side.$('.editor iframe')
  const b = await e.boundingBox()
  await side.mouse.click(b.x + b.width / 2, b.y + b.height / 2)
  await sov(1500)
  assert.ok(await side.evaluate(() => document.activeElement === document.querySelector('.editor iframe')))
})

await prove('skillet kan dras, og bredden huskes', async () => {
  const b = await (await side.$('.skille')).boundingBox()
  await side.mouse.move(b.x + 3, 400)
  await side.mouse.down()
  await side.mouse.move(b.x + 163, 400, { steps: 8 })
  await side.mouse.up()
  const bredde = await side.$eval('.samtalekolonne', (e) => e.getBoundingClientRect().width / innerWidth)
  assert.ok(Math.abs(bredde - 0.4) < 0.02, `${bredde}`)
  assert.ok(Math.abs((await side.evaluate(() => Number(localStorage.getItem('cadifai-samtalebredde')))) - 0.4) < 0.02)
})

await prove('en agent uten skriving får ikke endret noe gjennom execute', async () => {
  const c = process.env.CONTAINER || 'cadifai-solidcraft-prove'
  const inne = (...a) => execFileSync('docker', ['exec', c, ...a], { encoding: 'utf8' })
  const uid = inne('stat', '-c', '%u', '/samtaler/3/12').trim()
  const merke = /intern\/opper\/([\w-]+)/.exec(inne('cat', `/okt/${uid}/hjem/zoo-settings.json`))[1]
  const kall = (tjener, name, args) =>
    JSON.parse(inne('curl', '-s', '-H', 'content-type: application/json', '-d', JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }), `http://127.0.0.1:18520/mcp/${merke}/${tjener}`)).result
  const for_ = await volum()
  for (const tjener of ['cadifai-les', 'cadifai-eksport']) {
    for (const [v, a] of [['execute', { command: 'solid.box', params: {} }], ['call_command', { id: 'edit.undo' }], ['batch', { commands: [{ command: 'edit.undo' }] }]]) {
      const r = kall(tjener, v, a)
      assert.equal(r.isError, true, `${tjener} ${v}: ${JSON.stringify(r)}`)
    }
  }
  const stengt = kall('cadifai', 'execute', { command: 'file.save', params: {} })
  assert.equal(stengt.isError, true)
  assert.equal(kall('cadifai-les', 'inspect_design', {}).isError, false)
  assert.equal(await volum(), for_)
})

await prove('et annet prosjekt i en ny fane: agenten i den gamle stopper og endrer ingenting', async () => {
  const nytt = async (navn) => {
    const id = (await api('/api/prosjekter', { navn })).d.prosjekt.id
    assert.equal((await api(`/api/prosjekter/${id}/lagre`, { tekst: plate, melding: 'Plate', forelder: null })).status, 200)
    return id
  }
  const [a, b] = [await nytt('Fane A'), await nytt('Fane B')]
  await side.goto(`${base}/#/p/${a}`)
  await side.reload()
  await klar()
  await sov(6000)
  await skriv('Knekk platen til en L.')
  await iZoo('Hvilken K-faktor bruker verkstedet?', 90000)
  const gammel = side
  side = await gammel.browserContext().newPage()
  await side.setViewport({ width: 1600, height: 950 })
  side.on('pageerror', (e) => feil.push(`pageerror: ${String(e).slice(0, 300)}`))
  await side.goto(`${base}/#/p/${b}`)
  await klar()
  await zoo()
  await sov(8000)
  const ny = side
  side = gammel
  await side.bringToFront()
  const igjen = await (await zoo()).evaluate(() => document.body.innerText)
  await bilde('avloest')
  assert.ok(!igjen.includes('Bruk 0,44'), 'spørsmålet står fortsatt i den gamle fanen')
  assert.equal(await volum(), 5040)
  side = ny
  await side.bringToFront()
  assert.equal(await volum(), 5040, 'designet i den nye fanen er urørt')
  assert.equal((await api(`/api/prosjekter/${a}/samtaler`)).d.samtaler.length, 1)
  assert.equal((await api(`/api/prosjekter/${b}/samtaler`)).d.samtaler.length, 0)
  // I den nye fanen virker agentene.
  await skriv('Knekk platen til en L.')
  await iZoo('Hvilken K-faktor bruker verkstedet?', 90000)
  await bilde('ny-fane')
  assert.equal((await api(`/api/prosjekter/${b}/samtaler`)).d.samtaler.length, 1)
  assert.equal((await api(`/api/prosjekter/${a}/samtaler`)).d.samtaler.length, 1)
  await gammel.close()
})

await prove('Nina i samme firma leser samtalen, og kan ikke slette den', async () => {
  side = await nySide()
  await person('flere')
  await side.goto(base + '/', { waitUntil: 'networkidle0' })
  await tekst('Nina To')
  await api('/api/firma', { firma: 3 })
  await side.goto(`${base}/#/p/${pid}`)
  await side.reload()
  await klar()
  await klikk('Samtaler')
  await side.waitForSelector('[data-test=samtaleliste] .om', { timeout: 15000 })
  assert.equal(await side.$('[data-test=samtaleliste] [aria-label="Slett samtalen"]'), null)
  await side.click('[data-test=samtaleliste] .om')
  await side.waitForSelector('[data-test=utskrift]', { timeout: 15000 })
  const t = await side.$eval('[data-test=utskrift]', (e) => e.innerText)
  for (const s of ['Knekk platen til en L.', 'Hvilken K-faktor bruker verkstedet?', 'Bruk 0,44', 'Trykk Lagre']) assert.ok(t.includes(s), `${s} mangler i:\n${t}`)
  await bilde('innsyn')
  assert.equal((await api(`/api/prosjekter/${pid}/samtaler/${sid}`, undefined, 'DELETE')).status, 404)
})

await prove('Ola i et annet firma når ikke samtalen', async () => {
  side = await nySide()
  await person('ola')
  await side.goto(base + '/', { waitUntil: 'networkidle0' })
  await tekst('Bergverk Mek AS')
  assert.equal((await api(`/api/prosjekter/${pid}/samtaler`)).status, 404)
  assert.equal((await api(`/api/prosjekter/${pid}/innsyn/12/${sid}`)).status, 404)
})

await prove('ingen feil i flaten underveis', async () => assert.deepEqual(feil, []))

await nettleser.close()
console.log(`\n${ok} av ${antall} prøver gikk. Skjermbilder i ${bilder}`)
