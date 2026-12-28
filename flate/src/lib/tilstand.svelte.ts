// Det hele flaten deler: hvem som er logget inn, og meldingene nederst.

import type { Meg } from './api'

export const okt = $state<{ meg: Meg | null; utlopt: boolean }>({ meg: null, utlopt: false })

/**
 * Arbeidsflaten setter `spor` når et prosjekt er åpent. Den som vil bort
 * fra prosjektet, spør først: svaret er usant når personen vil bli.
 */
export const vakt: { spor: (() => Promise<boolean>) | null } = { spor: null }

export interface Melding {
  id: number
  tekst: string
  slag: 'ok' | 'feil' | 'info'
}

export const meldinger = $state<Melding[]>([])
let neste = 1

/** En kort melding nederst på siden. Feil står lenger enn resten. */
export function si(tekst: string, slag: Melding['slag'] = 'ok') {
  const id = neste++
  meldinger.push({ id, tekst, slag })
  while (meldinger.length > 3) meldinger.shift()
  setTimeout(() => lukk(id), slag === 'feil' ? 12000 : 4000)
}

export function lukk(id: number) {
  const i = meldinger.findIndex((m) => m.id === id)
  if (i >= 0) meldinger.splice(i, 1)
}
