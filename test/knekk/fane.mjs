// Prøver at en agent kan modellere i den åpne fanen: platen i plate.json
// knekkes til en L med kommandoene i kommandoer.json, sendt gjennom
// `window.solidcraft` i den innebygde editoren (`?embed=editor`). Det er
// den samme veien verktøyene til hugren skal gå i etappe 2.
//
// Kjøres fra test/ (puppeteer-core ligger der), mot en adresse som
// serverer solidcraft-web uten innlogging:
//
//   docker cp cadifai-solidcraft:/opt/solidcraft/web /tmp/sc-web
//   (cd /tmp/sc-web && python3 -m http.server 8899 --bind 127.0.0.1) &
//   node knekk/fane.mjs 'http://127.0.0.1:8899/index.html?embed=editor'
//
// Ventet: 5040 mm³ før, 7147,2 mm³ etter, og 5040 mm³ igjen etter ett angre.
import fs from 'node:fs'
import path from 'node:path'
import assert from 'node:assert/strict'
import puppeteer from 'puppeteer-core'

const her = path.dirname(new URL(import.meta.url).pathname)
const adresse = process.argv[2]
if (!adresse) {
  console.error('Bruk: node knekk/fane.mjs <adressen til solidcraft-web med ?embed=editor>')
  process.exit(2)
}
const plate = fs.readFileSync(path.join(her, 'plate.json'), 'utf8')
const kommandoer = JSON.parse(fs.readFileSync(path.join(her, 'kommandoer.json'), 'utf8')).commands

const nettleser = await puppeteer.launch({
  executablePath: process.env.CHROME || '/usr/bin/google-chrome',
  headless: 'new',
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-gl=angle', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--window-size=1500,900'],
})
try {
  const side = await nettleser.newPage()
  await side.setViewport({ width: 1500, height: 900 })
  await side.goto(adresse, { waitUntil: 'load', timeout: 120000 })
  await side.waitForFunction(() => window.solidcraft && typeof window.solidcraft.request === 'function', { timeout: 120000 })

  const ut = await side.evaluate(async (plate, kommandoer) => {
    const sc = window.solidcraft
    const volum = async () => (await sc.inspect({ measure: true })).bodies.map((b) => b.volume_mm3)
    for (let n = 0; n < 60; n++) {
      try { await sc.request('document.revision'); break } catch { await new Promise((f) => setTimeout(f, 500)) }
    }
    await sc.request('document.import', { text: plate, name: 'plate' })
    const r = { for: await volum(), steg: [] }
    const start = performance.now()
    for (const k of kommandoer) {
      try { await sc.execute(k.command, k.params); r.steg.push(`${k.command} ok`) } catch (e) { r.steg.push(`${k.command} FEIL: ${e.message}`) }
    }
    r.ms = Math.round(performance.now() - start)
    r.etter = await volum()
    await sc.execute('edit.undo')
    r.angret = await volum()
    r.kommandoer = (await sc.commands()).length
    return r
  }, plate, kommandoer)

  console.log(JSON.stringify(ut, null, 1))
  assert.equal(ut.steg.filter((s) => s.endsWith(' ok')).length, kommandoer.length, 'en kommando feilet')
  assert.ok(Math.abs(ut.for[0] - 5040) < 0.01, 'platen har ikke volumet 5040 mm³')
  assert.ok(Math.abs(ut.etter[0] - 7147.2013) < 0.01, 'L-en har ikke volumet 7147,2 mm³')
  assert.ok(Math.abs(ut.angret[0] - 5040) < 0.01, 'ett angre tok ikke flensen bort')
  console.log('Besto: platen ble en L i fanen, og ett angre tok flensen bort.')
} finally {
  await nettleser.close()
}
