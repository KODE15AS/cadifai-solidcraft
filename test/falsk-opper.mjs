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
// Kall som strømmer, kommer fra Zoo Code (etappe 2). Der er manuset
// knekken i test/knekk: Dirigent leser designet og gir Plate oppgaven,
// Plate spør kunden om K-faktoren, knekker platen og melder seg ferdig.
//
// Bruk:  node falsk-opper.mjs <port> [adressen den lytter på]
// GET /prove/kall gir alle kallene som er mottatt (uten nøkkelen).

import fs from 'node:fs'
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

// --- Zoo Code: kall som strømmer ---
const knekk = JSON.parse(fs.readFileSync(new URL('./knekk/kommandoer.json', import.meta.url), 'utf8')).commands
const ren = (c) => (typeof c === 'string' ? c : Array.isArray(c) ? c.map((d) => d.text || '').join('\n') : '')

function nesteZoo(inn) {
  const navn = (inn.tools || []).map((v) => v.function.name)
  // Uten verktøy er det Zoo Code som vil ha en tittel eller et sammendrag.
  if (!navn.length) return { content: 'Knekk av plate' }
  const mcp = (v) => navn.find((n) => n.endsWith(`--${v}`) || n.endsWith(`_${v}`)) || v
  const system = ren(inn.messages.find((m) => m.role === 'system')?.content)
  const oppdrag = ren(inn.messages.find((m) => m.role === 'user')?.content)
  const kalt = inn.messages.filter((m) => m.role === 'assistant').flatMap((m) => m.tool_calls || []).map((c) => c.function.name)
  const har = (v) => kalt.some((n) => n.endsWith(v))
  const ferdig = (t) => verktoy('attempt_completion', { result: t })
  if (/Du er Plate i/.test(system)) {
    if (!har('inspect_design')) return verktoy(mcp('inspect_design'), { measure: true })
    if (!har('ask_followup_question')) return verktoy('ask_followup_question', { question: 'Hvilken K-faktor bruker verkstedet?', follow_up: [{ text: 'Bruk 0,44', mode: null }, { text: 'Bruk 0,40', mode: null }] })
    if (!har('batch')) return verktoy(mcp('batch'), { commands: knekk })
    return ferdig('Platen er knekt til en L. Volumet er 7147 mm³.')
  }
  if (!/knekk/i.test(oppdrag)) return ferdig('Hei. Hva vil du ha laget?')
  if (!har('inspect_design')) return verktoy(mcp('inspect_design'), {})
  if (!har('new_task')) return verktoy('new_task', { mode: 'plate', message: 'Knekk platen Body1 til en L med flenshøyde 25 mm. Spør kunden om K-faktoren.', todos: null })
  return ferdig('Platen er en L nå. Trykk Lagre når du er fornøyd.')
}

function strom(res, melding) {
  res.writeHead(200, { 'content-type': 'text/event-stream' })
  const id = `prove-${++teller}`
  const send = (x) => res.write(`data: ${JSON.stringify({ id, object: 'chat.completion.chunk', model: 'prove/manus', ...x })}\n\n`)
  const del = (delta, finish_reason = null) => send({ choices: [{ index: 0, delta, finish_reason }] })
  del({ role: 'assistant', content: melding.content || '' })
  for (const [index, k] of (melding.tool_calls || []).entries()) del({ tool_calls: [{ index, ...k }] })
  del({}, melding.tool_calls ? 'tool_calls' : 'stop')
  send({ choices: [], usage: { prompt_tokens: 1000, completion_tokens: 50, total_tokens: 1050, cost: 0.004 } })
  res.end('data: [DONE]\n\n')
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
    const oppdrag = ren(inn.messages.find((m) => m.role === 'user')?.content)
    kall.push({ strom: inn.stream === true, bruk: inn.stream_options?.include_usage === true, agent: /Du er (\S+) i Cadifai/.exec(ren(inn.messages[0]?.content))?.[1], merker: req.headers['x-opper-tags'], nokkel: !!req.headers.authorization, modell: inn.model, verktoy: (inn.tools || []).map((v) => v.function.name), meldinger: inn.messages.length, system: inn.messages[0]?.role === 'system', maks: inn.max_tokens })
    if (/\b500\b/.test(oppdrag) && !kall.some((k) => k.feilet)) {
      kall[kall.length - 1].feilet = true
      res.writeHead(500, { 'content-type': 'application/json' })
      return res.end(JSON.stringify({ error: { message: 'prøvefeil' } }))
    }
    try {
      if (inn.stream) return strom(res, nesteZoo(inn))
      svar(res, neste(inn.messages))
    } catch (e) {
      res.writeHead(400, { 'content-type': 'application/json' })
      res.end(JSON.stringify({ error: { message: String(e) } }))
    }
  })
  .listen(port, process.argv[3] || '127.0.0.1', () => console.log(`Falsk Opper på http://127.0.0.1:${port}`))
