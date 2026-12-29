// Åpner et vindu mot code-serveren til hver av de to kontaktene i
// prøvecontaineren, så Zoo Code starter og minnet kan måles. Vinduene
// står oppe i så mange sekunder som første argument sier (30 uten).
// Kjøres fra test/ (puppeteer-core ligger der): node okt-prove/vindu.mjs
import puppeteer from 'puppeteer-core'

const sekunder = Number(process.argv[2] || 30)
const nettleser = await puppeteer.launch({
  executablePath: process.env.CHROME || '/usr/bin/google-chrome',
  headless: 'new',
  args: ['--no-sandbox', '--window-size=700,900'],
})
const start = Date.now()
for (const [navn, port] of [['a', 18531], ['b', 18532]]) {
  const side = await nettleser.newPage()
  await side.goto(`http://127.0.0.1:${port}/?folder=/okt/${navn}/tom`, { waitUntil: 'domcontentloaded', timeout: 60000 })
  await side.waitForSelector('.monaco-workbench', { timeout: 60000 })
  console.log(`  arbeidsflaten til kontakt ${navn} er oppe etter ${Date.now() - start} ms`)
}
await new Promise((ferdig) => setTimeout(ferdig, sekunder * 1000))
await nettleser.close()
