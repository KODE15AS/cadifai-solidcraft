// Prøver flaten ende til ende i headless Chrome, mot en tjener som kjører
// med falsk Kontakter og falsk Opper. Løpet er det samme som prøven i
// handoveren: logge inn, lage en del, lagre tre revisjoner, se diff,
// rulle tilbake, be hugren om en variant og godta den.
//
// Bruk:  node flate-prove.mjs [http://127.0.0.1:18520]
// Miljø: KONTAKTER (adressen til den falske), CHROME (programmet),
//        BILDER (mappe for skjermbilder), KREV_OCCT=1 når eksporten skal
//        være produksjonsklar (i containeren), MOBIL=1 for smal skjerm.

import fs from 'node:fs'
import assert from 'node:assert/strict'
import puppeteer from 'puppeteer-core'

const base = process.argv[2] || 'http://127.0.0.1:18520'
const kontakter = process.env.KONTAKTER || 'http://127.0.0.1:18521'
const bilder = process.env.BILDER || '/tmp/cadifai-flate-prove'
const krevOcct = process.env.KREV_OCCT === '1'
fs.mkdirSync(bilder, { recursive: true })

const nettleser = await puppeteer.launch({
  executablePath: process.env.CHROME || '/usr/bin/google-chrome',
  headless: 'new',
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-gl=angle', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--window-size=1500,900'],
})
const side = await nettleser.newPage()
await side.setViewport({ width: 1500, height: 900 })
const feil = []
side.on('pageerror', (e) => feil.push(`pageerror: ${String(e).slice(0, 300)}`))
side.on('console', (m) => {
  // Code-server og Zoo Code skriver sitt eget i konsollen. Samtalen har sin egen prøve.
  if (m.location()?.url?.includes('/ide/')) return
  if (m.type() === 'error' && !/favicon|Failed to load resource/.test(m.text())) feil.push(`console: ${m.text().slice(0, 300)}`)
})
side.on('dialog', (d) => d.accept())
side.on('response', (r) => {
  if (r.status() >= 500) feil.push(`${r.status()} ${r.url()}`)
})

let ok = 0
let nr = 0
async function prove(navn, f) {
  const start = Date.now()
  try {
    await f()
    ok++
    console.log(`  ok  ${navn} (${Date.now() - start} ms)`)
  } catch (e) {
    console.log(`FEIL  ${navn}\n      ${String(e.stack || e).split('\n').slice(0, 5).join('\n      ')}`)
    process.exitCode = 1
    await bilde(`feil-${navn.replace(/[^a-z0-9]+/gi, '-').slice(0, 40)}`)
  }
}
const bilde = (navn) => side.screenshot({ path: `${bilder}/${String(++nr).padStart(2, '0')}-${navn}.png` }).catch(() => {})
const person = (hvem) => fetch(`${kontakter}/prove/person?hvem=${hvem}`)

/** Venter til teksten står på siden. */
// Knapper og overskrifter står med store bokstaver (CSS), så store og små regnes som like.
const tekst = (t, frist = 20000) => side.waitForFunction((t) => document.body.innerText.toLowerCase().includes(t.toLowerCase()), { timeout: frist, polling: 100 }, t)
const borte = (t, frist = 20000) => side.waitForFunction((t) => !document.body.innerText.toLowerCase().includes(t.toLowerCase()), { timeout: frist, polling: 100 }, t)
const antall = (sel) => side.$$eval(sel, (e) => e.length)

/** Klikker knappen eller lenka med denne teksten (den siste som er synlig og ikke avslått). */
async function klikk(t, rot = 'body') {
  await side.waitForFunction(
    (t, rot) => {
      const alle = [...document.querySelectorAll(`${rot} button, ${rot} a`)].filter((e) => e.offsetParent !== null && !e.disabled && (e.textContent.replace(/\s+/g, ' ').trim() === t || e.getAttribute('aria-label') === t || e.title === t))
      const e = alle[alle.length - 1]
      if (!e) return false
      e.click()
      return true
    },
    { timeout: 15000, polling: 100 },
    t,
    rot,
  )
}

/** Åpner et panel i arbeidsflaten, om det ikke er åpent. */
const panel = (navn) =>
  side.$$eval('[role=tab]', (faner, navn) => {
    const f = faner.find((f) => f.textContent.trim().startsWith(navn))
    if (f.getAttribute('aria-selected') !== 'true') f.click()
  }, navn)

/** Rammen med editoren, og et kall til SolidCraft i den. */
const ramme = () => side.frames().find((f) => f.url().includes('/sc/'))
const sc = (metode, param) => ramme().evaluate((metode, param) => window.solidcraft.execute(metode, param), metode, param)
const maal = () => ramme().evaluate(() => window.solidcraft.inspect({ measure: true }))
const volum = async () => Math.round((await maal()).bodies.reduce((s, b) => s + (b.volume_mm3 ?? b.volume ?? 0), 0))
const klar = () => side.waitForFunction(() => !document.querySelector('.teppe'), { timeout: 240000, polling: 250 })
const revisjoner = () => antall('aside ol > li')

async function lagre(melding) {
  await tekst('Ulagrede endringer')
  await side.type('input.melding', melding)
  await klikk('Lagre')
  await tekst('Lagret som revisjon')
  await side.waitForFunction(() => /Lagret · [0-9a-f]{8}/.test(document.querySelector('.tilstand').innerText), { timeout: 10000 })
}

let prosjekt = ''

await prove('uten økt sendes personen til Kontakter og tilbake', async () => {
  await person('kari')
  await side.goto(base + '/', { waitUntil: 'networkidle0' })
  await tekst('Prosjekter')
  await tekst('Fjordlys Design AS')
  await tekst('Kari Fjord')
  assert.equal(await side.title(), 'Cadifai 3D-CAD')
  assert.ok(!(await side.content()).includes('SolidCraft'), 'forsiden skal ikke bruke navnet til SolidCraft')
  await bilde('prosjektliste-tom')
})

await prove('nytt prosjekt åpner editoren, lastet med framdrift', async () => {
  await klikk('Nytt prosjekt')
  await side.waitForSelector('#nytt-navn')
  await side.type('#nytt-navn', 'Brakett til føring')
  await klikk('Opprett og åpne')
  await side.waitForSelector('.teppe')
  await tekst('3D-motoren')
  await bilde('editor-laster')
  await klar()
  prosjekt = new URL(side.url()).hash.split('/')[2]
  await panel('Revisjoner')
  assert.match(prosjekt, /^[0-9a-f-]{36}$/)
  await tekst('Ikke lagret ennå')
  await tekst('Ingen revisjoner ennå')
  assert.equal(await side.$eval('button.cadify-btn-primary.liten', (b) => b.disabled), true, 'Lagre er avslått uten endringer')
})

await prove('en del modelleres og lagres som tre revisjoner', async () => {
  await sc('solid.box', { length: 60, width: 40, height: 10, body_name: 'Plate' })
  assert.equal(await volum(), 24000)
  await lagre('Plate 60 × 40 × 10')
  assert.equal(await revisjoner(), 1)
  await sc('parameters.change', { changes: { d1: '80 mm' } })
  await lagre('Lengde 80 mm')
  await sc('parameters.change', { changes: { d3: '20 mm' } })
  // Ctrl+S lagrer også, uten melding.
  await tekst('Ulagrede endringer')
  await side.keyboard.down('Control')
  await side.keyboard.press('s')
  await side.keyboard.up('Control')
  await side.waitForFunction(() => document.querySelectorAll('aside ol > li').length === 3, { timeout: 15000 })
  assert.equal(await volum(), 64000)
  await side.waitForFunction(() => [...document.querySelectorAll('aside ol img')].every((i) => i.complete && i.naturalWidth > 0), { timeout: 30000 })
  await bilde('tre-revisjoner')
})

await prove('diff: bilder fra samme kamera, endringer i ord, mål og tekstdiff', async () => {
  await klikk('Sammenlign to revisjoner')
  await tekst('Endringer i designet')
  await side.waitForFunction(() => [...document.querySelectorAll('.dialog figure img')].length === 2 && [...document.querySelectorAll('.dialog figure img')].every((i) => i.complete && i.naturalWidth > 0), { timeout: 30000 })
  const tabell = await side.$eval('.dialog .to', (e) => e.innerText)
  assert.match(tabell, /80 mm/)
  assert.match(tabell, /20 mm/)
  assert.match(tabell, /24\s000 mm³/)
  assert.match(tabell, /64\s000 mm³/)
  assert.match(tabell, /\+40\s000 mm³/)
  await bilde('diff-side-om-side')
  await klikk('Oppå hverandre')
  await side.waitForSelector('.dialog .glid input[type=range]')
  await bilde('diff-oppaa-hverandre')
  await side.$eval('.dialog details', (d) => (d.open = true))
  assert.ok((await antall('.dialog pre .ny')) > 0 && (await antall('.dialog pre .gammel')) > 0, 'tekstdiffen har linjer inn og ut')
  await klikk('Lukk')
  await side.waitForFunction(() => !document.querySelector('.dialog'))
})

await prove('en eldre revisjon åpnes, og siste hentes tilbake', async () => {
  await side.$$eval('aside ol > li', (li) => [...li[2].querySelectorAll('button')].find((b) => b.textContent.trim() === 'Åpne').click())
  await tekst('Du ser revisjon')
  await side.waitForFunction(() => document.querySelector('.tilstand').innerText.startsWith('Viser revisjon'))
  assert.equal(await volum(), 24000)
  await bilde('eldre-revisjon')
  await klikk('Tilbake til siste')
  await borte('Du ser revisjon')
  assert.equal(await volum(), 64000)
})

await prove('tilbakestilling lager en ny revisjon med det gamle innholdet', async () => {
  await side.$$eval('aside ol > li', (li) => [...li[1].querySelectorAll('button')].find((b) => b.textContent.trim() === 'Tilbakestill').click())
  await tekst('Tilbakestille designet?')
  await klikk('Tilbakestill', '.dialog')
  await tekst('Det ligger som ny revisjon')
  await side.waitForFunction(() => document.querySelectorAll('aside ol > li').length === 4, { timeout: 15000 })
  assert.equal(await volum(), 32000)
  assert.match(await side.$eval('aside ol > li', (li) => li.innerText), /Tilbakestilt til [0-9a-f]{8}: Lengde 80 mm/)
})

await prove('hugren lager en variant, og kunden godtar den', async () => {
  await panel('Forslag')
  await side.waitForSelector('#oppdrag')
  await tekst('Ingen forslag ennå')
  await side.type('#oppdrag', 'Lag en variant som er dobbelt så lang, og eksporter STEP.')
  await klikk('Send')
  await tekst('Venter på deg', 60000)
  const steg = await side.$eval('aside .steg', (e) => e.innerText)
  assert.match(steg, /Leste designet/)
  assert.match(steg, /Laget varianten «Dobbel/)
  assert.match(steg, /Tok et bilde/)
  assert.match(steg, /Eksporterte STEP/)
  await tekst('Svar fra hugren')
  await side.waitForFunction(() => [...document.querySelectorAll('aside .stegbilde')].every((i) => i.complete && i.naturalWidth > 0), { timeout: 30000 })
  await bilde('hugr-forslag')
  // Designet er urørt til kunden godtar.
  assert.equal(await volum(), 32000)

  await klikk('Vis i 3D')
  await tekst('Du ser forslaget fra hugren')
  assert.equal(await volum(), 64000)
  await bilde('hugr-forhaandsvisning')
  await klikk('Se endringene')
  await tekst('Godtar du, flettes forslaget inn')
  await side.waitForFunction(() => [...document.querySelectorAll('.dialog figure img')].every((i) => i.complete && i.naturalWidth > 0), { timeout: 30000 })
  await bilde('hugr-diff')
  await klikk('Godta forslaget')
  await tekst('Forslaget er godtatt')
  await borte('Du ser forslaget fra hugren')
  assert.equal(await volum(), 64000)
  await tekst('Godtatt')
  await panel('Revisjoner')
  await side.waitForFunction(() => document.querySelectorAll('aside ol > li').length === 5, { timeout: 15000 })
  const forste = await side.$eval('aside ol > li', (li) => li.innerText)
  assert.match(forste, /Godtatt forslag: Dobbel/)
  assert.match(forste, /Kari Fjord/)
  await bilde('godtatt-forslag')
})

await prove('et forslag kan forkastes, og designet er urørt', async () => {
  await panel('Forslag')
  await side.waitForSelector('#oppdrag')
  await side.type('#oppdrag', 'Lag en variant til.')
  await klikk('Send')
  await tekst('Venter på deg', 60000)
  await klikk('Forkast')
  await tekst('Forslaget er forkastet')
  await tekst('Forkastet')
  assert.equal(await volum(), 64000)
  await panel('Revisjoner')
  await side.waitForSelector('aside ol > li')
  assert.equal(await revisjoner(), 5)
})

await prove('STEP eksporteres og kontrolleres', async () => {
  await panel('Eksport')
  await tekst('Siste revisjon er')
  // Hugren eksporterte to ganger i forslagene sine.
  await side.waitForFunction(() => document.querySelectorAll('aside ul > li').length >= 1, { timeout: 15000 })
  const for_ = await antall('aside ul > li')
  await side.$$eval('aside .topp button', (b) => b[0].click())
  await side.waitForFunction((n) => document.querySelectorAll('aside ul > li').length === n + 1, { timeout: 120000 }, for_)
  const kort = await side.$eval('aside ul > li', (li) => li.innerText)
  if (krevOcct) {
    assert.match(kort, /^Produksjonsklar/)
    assert.match(kort, /64\s000 mm³/)
  } else {
    assert.match(kort, /produksjonsklar/i)
  }
  assert.ok(await side.$eval('aside ul > li a[download]', (a) => /\/eksporter\/[0-9a-f-]{36}\/fil$/.test(a.getAttribute('href'))))
  await bilde('eksport')
})

await prove('ulagrede endringer vaktes når personen går ut av prosjektet', async () => {
  await sc('parameters.change', { changes: { d2: '55 mm' } })
  await tekst('Ulagrede endringer')
  await klikk('Til prosjektene')
  await tekst('Du har ulagrede endringer')
  await bilde('ulagret-vakt')
  await klikk('Avbryt')
  assert.ok(side.url().includes(`#/p/${prosjekt}`), 'personen blir i prosjektet')
  await klikk('Til prosjektene')
  await tekst('Du har ulagrede endringer')
  await klikk('Forkast endringene')
  await tekst('Nytt prosjekt')
  await side.waitForFunction(() => document.querySelector('.kort .bilde img')?.naturalWidth > 0, { timeout: 30000 })
  await tekst('Brakett til føring')
  await bilde('prosjektliste')
})

await prove('forbruket til firmaet vises', async () => {
  await klikk('Forbruk')
  await tekst('Brukt denne måneden')
  await tekst('Siste jobber')
  const t = await side.$eval('main', (m) => m.innerText)
  assert.match(t, /Brakett til føring/)
  assert.match(t, /Lag en variant som er dobbelt så lang/)
  assert.match(t, /USD/)
  await bilde('forbruk')
})

await prove('om-dialogen krediterer motoren og lenker til lisensene', async () => {
  await side.click('.brukerknapp')
  await klikk('Om Cadifai 3D-CAD')
  await tekst('SolidCraft 0.76.0')
  const lenker = await side.$$eval('.dialog a', (a) => a.map((x) => x.getAttribute('href')))
  for (const l of lenker.filter((l) => l.startsWith('/sc/'))) {
    const svar = await side.evaluate((l) => fetch(l).then((r) => r.status), l)
    assert.equal(svar, 200, l)
  }
  await bilde('om')
  await klikk('Lukk')
})

await prove('en utløpt økt tar ikke designet: innlogging i ny fane, og arbeidet fortsetter', async () => {
  await klikk('Prosjekter')
  await klikk('Åpne Brakett til føring')
  await klar()
  await sc('parameters.change', { changes: { d2: '45 mm' } })
  await tekst('Ulagrede endringer')
  // Kontakter logger personen ut. Tjeneren merker det ved neste sjekk.
  await person('')
  await new Promise((r) => setTimeout(r, 11000))
  await klikk('Lagre')
  await tekst('Økten er utløpt', 30000)
  await bilde('okt-utlopt')
  const [fane] = await Promise.all([new Promise((r) => nettleser.once('targetcreated', (t) => r(t.page()))), klikk('Logg inn i ny fane')])
  await fane.waitForSelector('#logg-inn', { timeout: 15000 })
  await fane.click('#logg-inn')
  await borte('Økten er utløpt', 30000)
  // Designet med den ulagrede endringen står urørt, og kan lagres.
  assert.equal(await volum(), 72000)
  await lagre('Bredde 45 mm')
})

await prove('firmaene er adskilt: et annet firma ser ikke prosjektet', async () => {
  await person('ola')
  await side.goto(base + '/oidc/logg-ut', { waitUntil: 'networkidle0' }).catch(() => {})
  await person('ola')
  await side.goto(base + '/', { waitUntil: 'networkidle0' })
  await tekst('Bergverk Mek AS')
  await tekst('Ingen prosjekter ennå')
  await side.goto(`${base}/#/p/${prosjekt}`, { waitUntil: 'networkidle0' })
  await side.reload({ waitUntil: 'networkidle0' })
  await tekst('Prosjektet kan ikke åpnes')
  await bilde('annet-firma')
})

await prove('en person i to firmaer bytter mellom dem', async () => {
  await side.goto(base + '/oidc/logg-ut', { waitUntil: 'networkidle0' }).catch(() => {})
  await person('flere')
  await side.goto(base + '/', { waitUntil: 'networkidle0' })
  await tekst('Nina To')
  await tekst('Brakett til føring')
  await side.click('.brukerknapp')
  await tekst('Arbeider for')
  await bilde('firmavalg')
  await klikk('Bergverk Mek AS')
  await tekst('Ingen prosjekter ennå')
  await side.click('.brukerknapp')
  await klikk('Fjordlys Design AS')
  await tekst('Brakett til føring')
})

await prove('ingen feil i nettleseren underveis', async () => {
  assert.deepEqual(feil, [])
})

await nettleser.close()
console.log(`\n${ok} av 16 prøver gikk. Skjermbilder i ${bilder}`)
