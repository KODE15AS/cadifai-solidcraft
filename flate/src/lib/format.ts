// Tall og tider slik de skrives på norsk.

const tall0 = new Intl.NumberFormat('nb-NO', { maximumFractionDigits: 0 })
const tall2 = new Intl.NumberFormat('nb-NO', { maximumFractionDigits: 2 })
const dato = new Intl.DateTimeFormat('nb-NO', { day: 'numeric', month: 'short', year: 'numeric' })
const klokke = new Intl.DateTimeFormat('nb-NO', { hour: '2-digit', minute: '2-digit' })

export const heltall = (n: number | null | undefined) => (n == null ? '–' : tall0.format(n))
export const desimal = (n: number | null | undefined) => (n == null ? '–' : tall2.format(n))

/** «i dag kl. 14.32», «i går kl. 09.10» eller «12. des. 2026 kl. 14.32». */
export function tid(iso: string | null | undefined): string {
  if (!iso) return ''
  const t = new Date(iso)
  const naa = new Date()
  const dager = Math.round((new Date(naa.getFullYear(), naa.getMonth(), naa.getDate()).getTime() - new Date(t.getFullYear(), t.getMonth(), t.getDate()).getTime()) / 86400000)
  const kl = `kl. ${klokke.format(t)}`
  if (dager === 0) return `i dag ${kl}`
  if (dager === 1) return `i går ${kl}`
  return `${dato.format(t)} ${kl}`
}

export function storrelse(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${desimal(bytes / 1024)} kB`
  return `${desimal(bytes / 1024 / 1024)} MB`
}

/** Yttermål som «80 × 40 × 12 mm». */
export function yttermaal(s: number[] | undefined | null): string {
  if (!s || s.length !== 3) return '–'
  return `${s.map((v) => desimal(v)).join(' × ')} mm`
}

export function usd(n: number | null | undefined): string {
  if (n == null) return '–'
  return `${new Intl.NumberFormat('nb-NO', { minimumFractionDigits: 2, maximumFractionDigits: 4 }).format(n)} USD`
}
