// Falsk Opper for prøvene: `POST /chat/completions` som en modell med
// verktøykall. «Modellen» er et fast manus som leser designet, lager en
// variant av den første parameteren den finner, tar et bilde, eksporterer
// STEP og svarer kunden. Slik prøves hele løkka til hugren uten nøkkel
// og uten kostnad.
//
// Oppdraget styrer manuset:
//   «… ugyldig …»  prøver først en parameter som ikke finnes
//   «… bare svar …» svarer uten å endre noe
//   «… 500 …»       Opper svarer 500 på første kall
//
// Bruk:  node falsk-opper.mjs <port>
// GET /prove/kall gir alle kallene som er mottatt (uten nøkkelen).

import http from 'node:http'

const port = Number(process.argv[2] || 18522)
const kall = []
let teller = 0

function svar(res, melding, inn = 1200, ut = 80) {
  res.writeHead(200, { 'content-type': 'application/json', 'x-opper-cost': '0.0042' })
  res.end(JSON.stringify({ id: `prove-${++teller}`, object: 'chat.completion', model: 'prove/manus', choices: [{ index: 0, finish_reason: melding.tool_calls ? 'tool_calls' : 'stop', message: { role: 'assistant', ...melding } }], usage: { prompt_tokens: inn, completion_tokens: ut, total_tokens: inn + ut } }))
}

const verktoy = (navn, args) => ({ content: null, tool_calls: [{ id: `kall_${++teller}`, type: 'function', function: { name: navn, arguments: JSON.stringify(args) } }] })

function neste(meldinger) {
  const oppdrag = meldinger.find((m) => m.role === 'user')?.content || ''
  const resultater = meldinger.filter((m) => m.role === 'tool').map((m) => m.content)
  const kalt = meldinger.filter((m) => m.role === 'assistant').flatMap((m) => m.tool_calls || []).map((c) => c.function.name)
  if (/bare svar/i.test(oppdrag)) return { content: 'Dette kan jeg ikke løse med parameterne designet har. Ingenting er endret.' }
  if (kalt.length === 0) return verktoy('les_design', {})
  const design = JSON.parse(resultater[0])
  const p = design.parametre[0]
  if (!p) return { content: 'Designet har ingen parametere jeg kan endre. Ingenting er endret.' }
  if (/ugyldig/i.test(oppdrag) && !kalt.includes('endre_parameter')) return verktoy('endre_parameter', { navn: 'finnes_ikke', uttrykk: '10 mm' })
  if (!kalt.includes('lag_variant')) {
    const ny = Math.round(Number(p.verdi) * 2)
    return verktoy('lag_variant', { navn: `Dobbel ${p.navn}`, beskrivelse: `${p.navn} er doblet fra ${p.verdi} til ${ny} mm.`, parametre: { [p.navn]: `${ny} mm` } })
  }
  if (!kalt.includes('bilde')) return verktoy('bilde', { visning: 'iso' })
  if (!kalt.includes('eksporter_step')) return verktoy('eksporter_step', {})
  const eksport = JSON.parse(resultater[resultater.length - 1].replace(/^FEIL: /, '{"feil":true}') || '{}')
  const sett = meldinger.some((m) => Array.isArray(m.content) && m.content.some((d) => d.type === 'image_url' && d.image_url.url.startsWith('data:image/png;base64,')))
  return { content: `Jeg har laget varianten «Dobbel ${p.navn}»: ${p.navn} er endret fra ${p.uttrykk} til ${Math.round(Number(p.verdi) * 2)} mm. STEP-fila er ${eksport.produksjonsklar ? 'produksjonsklar' : 'ikke produksjonsklar'}.${sett ? ' Bildet er kontrollert.' : ''}` }
}

http
  .createServer(async (req, res) => {
    if (req.url === '/prove/kall') {
      res.writeHead(200, { 'content-type': 'application/json' })
      return res.end(JSON.stringify(kall))
    }
    if (req.method !== 'POST' || !req.url.endsWith('/chat/completions')) {
      res.writeHead(404)
      return res.end()
    }
    let t = ''
    for await (const b of req) t += b
    const inn = JSON.parse(t)
    const oppdrag = inn.messages.find((m) => m.role === 'user')?.content || ''
    kall.push({ merker: req.headers['x-opper-tags'], nokkel: !!req.headers.authorization, modell: inn.model, verktoy: (inn.tools || []).map((v) => v.function.name), meldinger: inn.messages.length, system: inn.messages[0]?.role === 'system', maks: inn.max_tokens })
    if (/\b500\b/.test(oppdrag) && !kall.some((k) => k.feilet)) {
      kall[kall.length - 1].feilet = true
      res.writeHead(500, { 'content-type': 'application/json' })
      return res.end(JSON.stringify({ error: { message: 'prøvefeil' } }))
    }
    try {
      svar(res, neste(inn.messages))
    } catch (e) {
      res.writeHead(400, { 'content-type': 'application/json' })
      res.end(JSON.stringify({ error: { message: String(e) } }))
    }
  })
  .listen(port, '127.0.0.1', () => console.log(`Falsk Opper på http://127.0.0.1:${port}`))
