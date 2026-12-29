// Kallene til tjeneren, og økten.
//
// Økten varer en time. Den fornyes i en skjult ramme før den går ut
// (`prompt=none` hos Kontakter), så siden aldri lastes på nytt: da ville
// et ulagret design gått tapt. Går økten ut likevel, sier `okt.utlopt`
// fra, og flaten ber personen logge inn i en egen fane.

import { okt, si } from './tilstand.svelte'

export interface Firma {
  id: number
  navn: string
}
export interface Meg {
  person: { id: string; navn: string }
  firma: Firma | null
  firmaer: Firma[]
  okt_sekunder: number
  solidcraft: { versjon: string; sti: string }
  hugr: { klar: boolean; modell: string; modeller: string[]; tokens_brukt: number; tokens_tak: number }
}
export interface Prosjekt {
  id: string
  navn: string
  opprettet: string
  opprettet_av_navn: string
  endret: string
  hode?: string | null
}
export interface Revisjon {
  id: string
  kort: string
  foreldre: string[]
  forfatter: string
  tid: string
  melding: string
  detaljer: string
  fletting: boolean
  hugr: boolean
}
export interface Endring {
  slag: 'parameter' | 'steg' | 'annet'
  hva: 'lagt_til' | 'fjernet' | 'endret'
  navn: string
  felt: string | null
  fra: string | null
  til: string | null
}
export interface Maal {
  legemer?: number
  volum_mm3?: number
  areal_mm2?: number
  masse_g?: number
  grenser?: { min: number[]; maks: number[]; storrelse: number[] } | null
  feil?: { steg: string; feil: string }[]
  feil_maaling?: string
}
export interface Diff {
  fra: string
  til: string
  endringer: Endring[]
  tekstdiff: string
  maal: { fra: Maal; til: Maal }
}
export interface Steg {
  tid: string
  slag: 'verktoy' | 'tekst'
  navn?: string
  argumenter?: Record<string, any>
  ok?: boolean
  resultat?: any
  revisjon?: string
  tekst?: string
}
export interface Forslag {
  id: string
  oppdrag: string
  status: 'venter' | 'arbeider' | 'klart' | 'uten_endring' | 'feilet' | 'stoppet' | 'godtatt' | 'forkastet'
  basis: string
  hode: string | null
  tittel: string
  svar: string
  steg: Steg[]
  feil: string | null
  bestilt_av_navn: string
  opprettet: string
  ferdig: string | null
  avgjort: string | null
  flettet: string | null
}
export interface Samtale {
  id: string
  kontakt: string
  kontakt_navn: string
  tittel: string
  startet: string
  sist_brukt: string
  tokens: number
  kostnad_usd: number | null
  min: boolean
  vises: boolean
}
export interface Samtaleinnslag {
  ts: number
  hvem: 'kunde' | 'agent' | 'oppdrag'
  slag: 'tekst' | 'verktoy'
  agent: string
  tekst: string
}
export interface Eksport {
  id: string
  revisjon: string
  tid: string
  laget_av_navn: string
  sha256: string
  bytes: number
  produksjonsklar: boolean
  kontroll: {
    avvik: string[]
    occt: Record<string, any>
    solidcraft: { legemer: number; volum_mm3: number; areal_mm2: number }
    volumavvik_prosent: number | null
  }
}
export interface ForslagSvar {
  forslag: Forslag
  revisjoner: Revisjon[]
  eksporter: Eksport[]
  hovedgren: string | null
  hovedgren_flyttet: boolean
}

export class ApiFeil extends Error {
  constructor(
    public status: number,
    melding: string,
    public data: any = {},
  ) {
    super(melding)
  }
}

let fornyer: Promise<boolean> | null = null

/** Henter en ny økt uten å vise noe. Sant når det gikk. */
export function fornyOkt(): Promise<boolean> {
  fornyer ??= new Promise<boolean>((ferdig) => {
    const ramme = document.createElement('iframe')
    ramme.hidden = true
    const slutt = (ok: boolean) => {
      clearTimeout(frist)
      removeEventListener('message', hor)
      ramme.remove()
      fornyer = null
      ferdig(ok)
    }
    const hor = (e: MessageEvent) => {
      if (e.origin === location.origin && e.source === ramme.contentWindow && typeof e.data?.cadifaiFornyet === 'boolean') slutt(e.data.cadifaiFornyet)
    }
    const frist = setTimeout(() => slutt(false), 15000)
    addEventListener('message', hor)
    ramme.src = '/oidc/logg-inn?stille=1'
    document.body.append(ramme)
  })
  return fornyer
}

async function ett(sti: string, valg: { method?: string; json?: unknown }): Promise<Response> {
  return fetch(sti, {
    method: valg.method ?? (valg.json === undefined ? 'GET' : 'POST'),
    headers: valg.json === undefined ? undefined : { 'content-type': 'application/json' },
    body: valg.json === undefined ? undefined : JSON.stringify(valg.json),
    credentials: 'same-origin',
  })
}

/** Et kall som svarer med JSON. Fornyer økten én gang ved 401. */
export async function api<T = any>(sti: string, valg: { method?: string; json?: unknown } = {}): Promise<T> {
  let svar = await ett(sti, valg)
  if (svar.status === 401) {
    if (await fornyOkt()) svar = await ett(sti, valg)
    if (svar.status === 401) {
      okt.utlopt = true
      throw new ApiFeil(401, 'Økten er utløpt. Logg inn på nytt.')
    }
  }
  const tekst = await svar.text()
  let data: any = {}
  try {
    data = tekst ? JSON.parse(tekst) : {}
  } catch {
    data = { feil: tekst.slice(0, 300) }
  }
  if (!svar.ok) throw new ApiFeil(svar.status, data.feil || `Tjeneren svarte ${svar.status}.`, data)
  return data as T
}

/** Et kall som svarer med tekst (designet til en revisjon). */
export async function apiTekst(sti: string): Promise<string> {
  let svar = await ett(sti, {})
  if (svar.status === 401 && (await fornyOkt())) svar = await ett(sti, {})
  if (svar.status === 401) {
    okt.utlopt = true
    throw new ApiFeil(401, 'Økten er utløpt. Logg inn på nytt.')
  }
  if (!svar.ok) throw new ApiFeil(svar.status, `Tjeneren svarte ${svar.status}.`)
  return svar.text()
}

let fornyelse: ReturnType<typeof setTimeout> | undefined

/** Henter hvem som er logget inn, og setter klokka for neste fornyelse. */
export async function hentMeg(): Promise<Meg> {
  const meg = await api<Meg>('/api/meg')
  okt.meg = meg
  okt.utlopt = false
  clearTimeout(fornyelse)
  // Fem minutter før økten går ut. Etterpå hentes den nye fristen.
  const om = Math.max(30, meg.okt_sekunder - 300)
  fornyelse = setTimeout(async () => {
    if (await fornyOkt()) await hentMeg().catch(() => {})
    else okt.utlopt = true
  }, om * 1000)
  return meg
}

export const feiltekst = (e: unknown): string => (e instanceof Error ? e.message : String(e))

/** Viser en feil nederst på siden. En utløpt økt har sin egen dialog. */
export function visFeil(e: unknown) {
  if (e instanceof ApiFeil && e.status === 401) return
  si(feiltekst(e), 'feil')
}
