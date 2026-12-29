// Broen fra verktøyene til agentene til editoren i denne fanen
// (`tjener/src/bro.rs`). Fanen henter ett kall om gangen, utfører det mot
// `window.solidcraft` og svarer. Hva en agent får gjøre, avgjøres av
// tjeneren (`tjener/src/verktoy.rs`). Her slippes bare metodene den bruker.

import { fornyOkt } from './api'
import type { Editor } from './editor'

interface Kall {
  id: number
  kall: { metode: string; param: any }
}

export interface Vert {
  editor: () => Editor | null
  /** Hvorfor designet ikke kan leses eller endres nå. Tom når det går bra. */
  sperre: () => string
  /** Et kall fra en agent er utført. */
  utfort: () => void
  /** Økten på tjeneren er borte og må startes på nytt. */
  borte: () => void
}

const pause = (ms: number) => new Promise((r) => setTimeout(r, ms))

/** Sist noen brukte denne fanen. Kallene går til den som sist ble brukt. */
let brukt = Date.now()
export const merkBruk = () => (brukt = Date.now())

async function utfor(ed: Editor, k: Kall['kall']): Promise<unknown> {
  switch (k.metode) {
    case 'document.inspect':
    case 'document.export':
      return ed.les(k.metode, k.param)
    case 'engine.execute':
    case 'engine.batch':
      return ed.agentkall(k.metode, k.param)
    case 'cadifai.undo':
      return ed.angreAgent()
    default:
      throw new Error(`${k.metode} er ikke åpen for agentene.`)
  }
}

/** Starter broen. Svaret stopper den. */
export function startBro(prosjekt: string, vert: Vert): () => void {
  const fane = crypto.randomUUID()
  const avbryt = new AbortController()
  let levende = true
  const hendelser = ['pointerdown', 'keydown', 'focus'] as const
  for (const h of hendelser) addEventListener(h, merkBruk, true)

  async function svar(id: number, kropp: object) {
    const tekst = JSON.stringify({ id, ...kropp })
    // Svaret må fram: agenten venter på det. 410 betyr at ingen venter lenger.
    for (let i = 0; i < 3; i++) {
      try {
        const r = await fetch('/api/bro/svar', { method: 'POST', headers: { 'content-type': 'application/json' }, body: tekst })
        if (r.ok || r.status === 410) return
        if (r.status === 401) await fornyOkt()
      } catch {
        /* prøver igjen */
      }
      await pause(500)
    }
  }

  ;(async () => {
    while (levende) {
      if (!vert.editor()) {
        await pause(300)
        continue
      }
      try {
        const r = await fetch(`/api/bro/neste?${new URLSearchParams({ fane, prosjekt, stille: String(Date.now() - brukt) })}`, { signal: avbryt.signal })
        if (r.status === 204) continue
        if (r.status === 410) {
          vert.borte()
          await pause(2000)
          continue
        }
        if (r.status === 401) {
          await fornyOkt()
          await pause(2000)
          continue
        }
        if (!r.ok) {
          await pause(3000)
          continue
        }
        const k: Kall = await r.json()
        try {
          const sperre = vert.sperre()
          if (sperre) throw new Error(sperre)
          await svar(k.id, { ok: true, svar: (await utfor(vert.editor()!, k.kall)) ?? null })
        } catch (e) {
          await svar(k.id, { ok: false, feil: e instanceof Error ? e.message : String(e) })
        }
        vert.utfort()
      } catch {
        if (levende) await pause(2000)
      }
    }
  })()

  return () => {
    levende = false
    avbryt.abort()
    for (const h of hendelser) removeEventListener(h, merkBruk, true)
  }
}
