// Broen til editoren i rammen.
//
// SolidCraft kjøres uendret som innebygget editor (`?embed=editor`), fra
// samme adresse som denne siden, og lagrer ingenting i nettleseren. Siden
// når den som `frame.contentWindow.solidcraft` og flytter designet med tre
// kall (`docs/browser-api.md` i SolidCraft): `document.export`,
// `document.saved` og `document.import`. Tjeneren lagrer designet i Git.

interface SolidCraft {
  request(metode: string, param?: unknown): Promise<any>
}

export interface Eksportert {
  text: string
  revision: number
  document_id: unknown
}

export class Editor {
  private constructor(
    private ramme: HTMLIFrameElement,
    private app: SolidCraft,
  ) {}

  /**
   * Venter til editoren i rammen er klar. `framdrift` får prosenten og
   * teksten fra lasteskjermen til SolidCraft, som teller bytene av
   * WASM-pakken etter hvert som de kommer.
   */
  static async vent(ramme: HTMLIFrameElement, framdrift: (prosent: number | null, tekst: string) => void, levende: () => boolean = () => true, frist = 15 * 60_000): Promise<Editor> {
    const start = Date.now()
    for (;;) {
      if (!levende()) throw new Error('Avbrutt.')
      const vindu = ramme.contentWindow as (Window & { solidcraft?: SolidCraft }) | null
      let dok: Document | null = null
      try {
        dok = ramme.contentDocument
      } catch {
        dok = null
      }
      if (vindu?.solidcraft && typeof vindu.solidcraft.request === 'function') {
        // Kommandoene svarer først når den første rammen er tegnet.
        try {
          await vindu.solidcraft.request('document.revision')
          return new Editor(ramme, vindu.solidcraft)
        } catch {
          /* ikke klar ennå */
        }
      }
      const linje = dok?.getElementById('solidcraft_progress')
      const tekst = dok?.getElementById('solidcraft_progress_text')?.textContent ?? ''
      const verdi = linje?.getAttribute('aria-valuenow')
      const kjent = !!linje && !linje.classList.contains('unknown') && verdi != null
      framdrift(kjent ? Number(verdi) : null, tekst)
      if (dok?.getElementById('solidcraft_retry') && !(dok.getElementById('solidcraft_retry') as HTMLElement).hidden) {
        throw new Error('3D-motoren kunne ikke lastes ned. Sjekk nettforbindelsen og prøv igjen.')
      }
      if (Date.now() - start > frist) throw new Error('3D-motoren brukte for lang tid på å starte.')
      await new Promise((r) => setTimeout(r, 200))
    }
  }

  /** Tallet som flytter seg hver gang designet endres. */
  async revisjon(): Promise<number> {
    return (await this.app.request('document.revision')).revision
  }

  /** Bytter designet i editoren. Gir tallet det nye designet står på. */
  async importer(tekst: string, navn: string): Promise<number> {
    await this.app.request('document.import', { text: tekst, name: navn })
    return this.revisjon()
  }

  async eksporter(): Promise<Eksportert> {
    return this.app.request('document.export')
  }

  /** Sier til editoren at designet er lagret slik det var ved `revisjon`. */
  async lagret(revisjon: number): Promise<void> {
    try {
      await this.app.request('document.saved', { revision: revisjon })
    } catch {
      // Designet er endret etter eksporten. Det står da fortsatt som ulagret.
    }
  }

  /** Lar siden rundt fange Ctrl+S også når editoren har fokus. */
  lyttEtterLagre(lagre: () => void): () => void {
    const vindu = this.ramme.contentWindow
    if (!vindu) return () => {}
    const hor = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 's') {
        e.preventDefault()
        e.stopImmediatePropagation()
        lagre()
      }
    }
    vindu.addEventListener('keydown', hor, true)
    return () => vindu.removeEventListener('keydown', hor, true)
  }
}
