<script lang="ts">
  // Arbeidsflaten til ett prosjekt: samtalen med agentene til venstre,
  // editoren i en ramme, og panelene for revisjoner, forslag og eksport. Designet eies av tjeneren
  // (Git). Editoren får det med `document.import` og gir det fra seg med
  // `document.export`.
  import { onMount } from 'svelte'
  import { api, ApiFeil, apiTekst, feiltekst, type Forslag, type Prosjekt, type Revisjon, visFeil } from './api'
  import { merkBruk, startBro } from './bro'
  import { Editor } from './editor'
  import { tid } from './format'
  import { okt, si, vakt } from './tilstand.svelte'
  import Dialog from './Dialog.svelte'
  import Diff from './Diff.svelte'
  import Eksport from './Eksport.svelte'
  import Hugr from './Hugr.svelte'
  import Ikon from './Ikon.svelte'
  import Revisjoner from './Revisjoner.svelte'
  import Samtale from './Samtale.svelte'

  let { id, om }: { id: string; om: () => void } = $props()

  type Vist = { slag: 'siste' } | { slag: 'eldre'; rev: Revisjon } | { slag: 'forslag'; forslag: Forslag }
  type Panel = 'revisjoner' | 'hugr' | 'eksport'

  let prosjekt = $state<Prosjekt | null>(null)
  let borte = $state('')
  /** Siste revisjon på hovedgrenen, slik flaten kjenner den. */
  let hode = $state<string | null>(null)
  let revisjoner = $state<Revisjon[]>([])

  let ramme = $state<HTMLIFrameElement>()
  let editor = $state.raw<Editor | null>(null)
  let last = $state<{ prosent: number | null; tekst: string; feil: string }>({ prosent: null, tekst: '', feil: '' })
  /** Tallet editoren står på nå, og tallet den sto på da designet sist var likt en revisjon. */
  let tall = $state(-1)
  let lagretTall = $state(-1)
  let vist = $state<Vist>({ slag: 'siste' })

  let melding = $state('')
  let lagrer = $state(false)
  let opptatt = $state('')
  let panel = $state<Panel | null>(null)
  let diff = $state<{ fra: string; til: string; forslag?: Forslag } | null>(null)
  let ulagretValg = $state<((v: 'lagre' | 'forkast' | 'avbryt') => void) | null>(null)
  let konflikt = $state(false)
  let tilbake = $state<Revisjon | null>(null)
  let nyttNavn = $state<string | null>(null)
  /** Teller opp når forslagene eller eksportene er endret herfra, så panelene henter på nytt. */
  let forslagEndret = $state(0)
  let eksportEndret = $state(0)

  // --- Samtalen til venstre ---
  // Skillet kan dras, og bredden huskes i nettleseren. Dobbeltklikk
  // setter den tilbake.
  const BREDDE = 'cadifai-samtalebredde'
  const SKJULT = 'cadifai-skjul-samtale'
  const STANDARD = 0.3
  let bredde = $state(Math.max(0.18, Math.min(Number(localStorage.getItem(BREDDE)) || STANDARD, 0.6)))
  let visSamtale = $state(innerWidth >= 900 && localStorage.getItem(SKJULT) !== 'ja')
  // Samtalen blir stående når den skjules: uten vindu stopper agenten.
  // svelte-ignore state_referenced_locally
  let harSamtale = $state(visSamtale)
  let startnr = $state(0)
  let kropp = $state<HTMLElement>()
  let drar = $state(false)
  /** Det siste i angrehistorikken er gjort av en agent. */
  let agentSist = $state(false)

  function byttSamtale() {
    visSamtale = !visSamtale
    if (visSamtale) harSamtale = true
    localStorage.setItem(SKJULT, visSamtale ? 'nei' : 'ja')
  }

  function settBredde(b: number) {
    bredde = Math.max(0.18, Math.min(b, 0.6))
    localStorage.setItem(BREDDE, String(bredde))
  }

  function startDra(e: PointerEvent & { currentTarget: HTMLElement }) {
    e.preventDefault()
    const el = e.currentTarget
    const hele = kropp!.getBoundingClientRect().width
    const [x, start] = [e.clientX, bredde]
    el.setPointerCapture(e.pointerId)
    drar = true
    const flytt = (ev: PointerEvent) => settBredde(start + (ev.clientX - x) / hele)
    const slipp = () => {
      el.removeEventListener('pointermove', flytt)
      el.removeEventListener('lostpointercapture', slipp)
      drar = false
    }
    el.addEventListener('pointermove', flytt)
    el.addEventListener('lostpointercapture', slipp)
  }

  function skilletast(e: KeyboardEvent) {
    const steg = e.key === 'ArrowLeft' ? -0.02 : e.key === 'ArrowRight' ? 0.02 : 0
    if (!steg) return
    e.preventDefault()
    settBredde(bredde + steg)
  }

  async function angreAgent() {
    if (!editor || opptatt || lagrer) return
    try {
      await editor.angreAgent()
      agentSist = await editor.sistAvAgent()
    } catch (e) {
      visFeil(e)
    }
  }

  const meg = $derived(okt.meg!)
  const ulagret = $derived(!!editor && vist.slag !== 'forslag' && tall !== lagretTall)
  const kanLagre = $derived(!!editor && !lagrer && !opptatt && vist.slag !== 'forslag' && (ulagret || vist.slag === 'eldre'))
  const vistRev = $derived(vist.slag === 'eldre' ? vist.rev.id : vist.slag === 'forslag' ? (vist.forslag.hode ?? null) : hode)

  const tilstand = $derived.by((): { prikk: string; tekst: string } => {
    if (!editor) return { prikk: 'cadify-prikk-gul', tekst: 'Starter 3D-motoren' }
    if (lagrer) return { prikk: 'cadify-prikk-gul', tekst: 'Lagrer' }
    if (vist.slag === 'forslag') return { prikk: '', tekst: 'Forhåndsvisning av forslag' }
    if (ulagret) return { prikk: 'cadify-prikk-gul', tekst: 'Ulagrede endringer' }
    if (vist.slag === 'eldre') return { prikk: '', tekst: `Viser revisjon ${vist.rev.kort}` }
    if (!hode) return { prikk: '', tekst: 'Ikke lagret ennå' }
    return { prikk: 'cadify-prikk-groenn', tekst: `Lagret · ${hode.slice(0, 8)}` }
  })

  const designsti = (rev: string) => `/api/prosjekter/${id}/revisjoner/${rev}/design`

  async function hentRevisjoner() {
    try {
      const svar = await api<{ hode: string | null; revisjoner: Revisjon[] }>(`/api/prosjekter/${id}/revisjoner`)
      revisjoner = svar.revisjoner
    } catch (e) {
      visFeil(e)
    }
  }

  /** Legger en revisjon i editoren. Etterpå er designet likt revisjonen. */
  async function importer(rev: string) {
    if (!editor || !prosjekt) return
    const tekst = await apiTekst(designsti(rev))
    lagretTall = tall = await editor.importer(tekst, prosjekt.navn)
  }

  onMount(() => {
    let levende = true
    let slippLagre = () => {}
    let slippBruk = () => {}
    const stoppBro = startBro(id, {
      editor: () => editor,
      sperre: () =>
        vist.slag === 'forslag'
          ? 'Kunden ser på et forslag, ikke på designet sitt. Ingenting er gjort. Be kunden godta det eller gå tilbake til sitt design.'
          : opptatt || lagrer
            ? 'Editoren er opptatt med å lagre eller åpne en revisjon. Ingenting er gjort. Prøv igjen.'
            : '',
      utfort: async () => {
        agentSist = (await editor?.sistAvAgent().catch(() => false)) ?? false
      },
      borte: () => {
        if (harSamtale) startnr++
      },
    })
    ;(async () => {
      try {
        const svar = await api<{ prosjekt: Prosjekt; hode: string | null }>(`/api/prosjekter/${id}`)
        prosjekt = svar.prosjekt
        hode = svar.hode
      } catch (e) {
        borte = feiltekst(e)
        return
      }
      hentRevisjoner()
      try {
        const ed = await Editor.vent(
          ramme!,
          (prosent, tekst) => {
            last.prosent = prosent
            last.tekst = tekst
          },
          () => levende,
        )
        if (!levende) return
        if (hode) {
          last.tekst = 'design'
          const tekst = await apiTekst(designsti(hode))
          lagretTall = tall = await ed.importer(tekst, prosjekt.navn)
        } else {
          // Et nytt prosjekt: det tomme designet får navnet til prosjektet.
          const tomt = await ed.eksporter()
          lagretTall = tall = await ed.importer(tomt.text, prosjekt.navn)
        }
        slippLagre = ed.lyttEtterLagre(() => lagre())
        slippBruk = ed.lyttEtterBruk(merkBruk)
        editor = ed
      } catch (e) {
        if (levende) last.feil = feiltekst(e)
      }
    })()

    vakt.spor = sporUlagret
    const forlat = (e: BeforeUnloadEvent) => {
      if (ulagret) e.preventDefault()
    }
    const tast = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 's') {
        e.preventDefault()
        lagre()
      }
    }
    addEventListener('beforeunload', forlat)
    addEventListener('keydown', tast)
    return () => {
      levende = false
      vakt.spor = null
      slippLagre()
      slippBruk()
      stoppBro()
      removeEventListener('beforeunload', forlat)
      removeEventListener('keydown', tast)
    }
  })

  // Følger med på om designet er endret siden det sist var likt en revisjon.
  $effect(() => {
    const ed = editor
    if (!ed) return
    const klokke = setInterval(async () => {
      try {
        const ny = await ed.revisjon()
        if (ny !== tall) agentSist = await ed.sistAvAgent()
        tall = ny
      } catch {
        /* editoren svarer ikke akkurat nå */
      }
    }, 700)
    return () => clearInterval(klokke)
  })

  /** Spør hva som skal skje med ulagrede endringer. Sant når det er greit å gå videre. */
  async function sporUlagret(): Promise<boolean> {
    if (!editor || vist.slag === 'forslag') return true
    try {
      tall = await editor.revisjon()
    } catch {
      /* bruker det siste tallet */
    }
    if (tall === lagretTall) return true
    const valg = await new Promise<'lagre' | 'forkast' | 'avbryt'>((svar) => (ulagretValg = svar))
    ulagretValg = null
    if (valg === 'lagre') return lagre()
    return valg === 'forkast'
  }

  async function lagre(tving = false): Promise<boolean> {
    if (!editor || lagrer || !prosjekt) return false
    if (vist.slag === 'forslag') {
      si('Dette er en forhåndsvisning. Godta forslaget, eller gå tilbake til ditt design.', 'info')
      return false
    }
    lagrer = true
    try {
      const ut = await editor.eksporter()
      const svar = await api<{ revisjon: string; uendret: boolean }>(`/api/prosjekter/${id}/lagre`, { json: { tekst: ut.text, melding, forelder: hode, tving } })
      await editor.lagret(ut.revision)
      lagretTall = ut.revision
      tall = await editor.revisjon()
      hode = svar.revisjon
      vist = { slag: 'siste' }
      if (svar.uendret) {
        si('Designet er likt den siste revisjonen. Ingenting nytt å lagre.', 'info')
      } else {
        si(`Lagret som revisjon ${svar.revisjon.slice(0, 8)}.`)
        melding = ''
      }
      await hentRevisjoner()
      return true
    } catch (e) {
      if (e instanceof ApiFeil && e.status === 409 && e.data.flyttet) {
        hode = e.data.hode ?? hode
        konflikt = true
        hentRevisjoner()
      } else {
        visFeil(e)
      }
      return false
    } finally {
      lagrer = false
    }
  }

  /** Bytter designet i editoren, etter å ha spurt om ulagrede endringer. */
  async function bytt(rev: string, ny: Vist, hva: string) {
    if (!editor || opptatt) return
    if (!(await sporUlagret())) return
    opptatt = hva
    try {
      await importer(rev)
      vist = ny
    } catch (e) {
      visFeil(e)
    } finally {
      opptatt = ''
    }
  }

  const aapne = (rev: Revisjon) => bytt(rev.id, rev.id === hode ? { slag: 'siste' } : { slag: 'eldre', rev }, 'Åpner revisjonen')
  const visSiste = () => hode && bytt(hode, { slag: 'siste' }, 'Åpner siste revisjon')
  const forhandsvis = (f: Forslag) => f.hode && bytt(f.hode, { slag: 'forslag', forslag: f }, 'Åpner forslaget')

  async function tilbakestill() {
    const rev = tilbake
    tilbake = null
    if (!rev || !editor || opptatt) return
    if (!(await sporUlagret())) return
    opptatt = 'Tilbakestiller'
    try {
      const svar = await api<{ revisjon: string; uendret: boolean }>(`/api/prosjekter/${id}/tilbakestill`, { json: { revisjon: rev.id } })
      hode = svar.revisjon
      await importer(svar.revisjon)
      vist = { slag: 'siste' }
      si(svar.uendret ? 'Designet er allerede likt denne revisjonen.' : `Tilbakestilt til ${rev.kort}. Det ligger som ny revisjon ${svar.revisjon.slice(0, 8)}.`, svar.uendret ? 'info' : 'ok')
      await hentRevisjoner()
    } catch (e) {
      visFeil(e)
    } finally {
      opptatt = ''
    }
  }

  /** Godta er kundens knapp: forslaget flettes inn og blir den nyeste revisjonen. */
  async function godta(f: Forslag) {
    if (!editor || opptatt) return
    if (!(await sporUlagret())) return
    opptatt = 'Godtar forslaget'
    try {
      const svar = await api<{ revisjon: string }>(`/api/prosjekter/${id}/forslag/${f.id}/godta`, { json: {} })
      hode = svar.revisjon
      await importer(svar.revisjon)
      vist = { slag: 'siste' }
      diff = null
      si(`Forslaget er godtatt og ligger som revisjon ${svar.revisjon.slice(0, 8)}.`)
      await hentRevisjoner()
    } catch (e) {
      visFeil(e)
    } finally {
      opptatt = ''
      forslagEndret++
    }
  }

  async function forkast(f: Forslag) {
    if (opptatt) return
    opptatt = 'Forkaster forslaget'
    try {
      await api(`/api/prosjekter/${id}/forslag/${f.id}/forkast`, { json: {} })
      diff = null
      if (vist.slag === 'forslag' && vist.forslag.id === f.id && hode) {
        await importer(hode)
        vist = { slag: 'siste' }
      }
      si('Forslaget er forkastet.', 'info')
    } catch (e) {
      visFeil(e)
    } finally {
      opptatt = ''
      forslagEndret++
    }
  }

  async function giNavn(e: SubmitEvent) {
    e.preventDefault()
    if (nyttNavn === null || !nyttNavn.trim()) return
    try {
      const svar = await api<{ prosjekt: Prosjekt }>(`/api/prosjekter/${id}`, { method: 'PATCH', json: { navn: nyttNavn } })
      prosjekt = svar.prosjekt
      nyttNavn = null
    } catch (e) {
      visFeil(e)
    }
  }

  const velg = (p: Panel) => (panel = panel === p ? null : p)
  const fokus = (el: HTMLInputElement) => {
    el.focus()
    el.select()
  }
  const lasttekst = $derived.by(() => {
    if (last.tekst === 'design') return 'Åpner designet'
    if (last.prosent === null) return 'Laster 3D-motoren'
    if (last.prosent >= 100 || /Starting/.test(last.tekst)) return 'Starter 3D-motoren'
    return `Laster 3D-motoren · ${last.prosent} %`
  })
</script>

{#if borte}
  <div class="midt">
    <div class="cadify-card">
      <h2>Prosjektet kan ikke åpnes</h2>
      <p>{borte}</p>
      <a class="cadify-btn cadify-btn-primary" href="#/">Til prosjektene</a>
    </div>
  </div>
{:else}
  <div class="flate">
    <header class="linje">
      <a class="ikonknapp" href="#/" title="Til prosjektene" aria-label="Til prosjektene"><Ikon navn="tilbake" /></a>
      <img class="ikon" src="/flate/cadify-ikon.png" alt="Cadifai" />
      <div class="navn">
        <strong title={prosjekt?.navn}>{prosjekt?.navn ?? ''}</strong>
        {#if prosjekt}
          <button class="ikonknapp liten" title="Gi nytt navn" aria-label="Gi prosjektet nytt navn" onclick={() => (nyttNavn = prosjekt!.navn)}><Ikon navn="blyant" storrelse={14} /></button>
        {/if}
      </div>
      <span class="tilstand" aria-live="polite"><span class="cadify-prikk {tilstand.prikk}"></span>{tilstand.tekst}</span>
      {#if agentSist && vist.slag !== 'forslag'}
        <button class="lenkeknapp" onclick={angreAgent} title="Tar bort alt det siste kallet fra agenten endret" data-test="angre-agent">Angre agentens siste endring</button>
      {/if}
      <div class="fyll"></div>
      <input
        class="felt melding"
        placeholder="Hva er endret? (valgfritt)"
        aria-label="Melding til revisjonen"
        maxlength="500"
        bind:value={melding}
        disabled={!editor || vist.slag === 'forslag'}
        onkeydown={(e) => e.key === 'Enter' && kanLagre && lagre()}
      />
      <button class="cadify-btn cadify-btn-primary liten" disabled={!kanLagre} onclick={() => lagre()} title="Lagre som ny revisjon (Ctrl+S)">
        <Ikon navn="lagre" storrelse={16} />Lagre
      </button>
      <button class={['samtaleknapp', visSamtale && 'paa']} aria-pressed={visSamtale} onclick={byttSamtale}><Ikon navn="hugr" storrelse={16} />Agenter</button>
      <div class="faner" role="tablist" aria-label="Paneler">
        <button role="tab" aria-selected={panel === 'revisjoner'} onclick={() => velg('revisjoner')}><Ikon navn="historikk" storrelse={16} />Revisjoner{#if revisjoner.length}<span class="antall">{revisjoner.length}</span>{/if}</button>
        <button role="tab" aria-selected={panel === 'hugr'} onclick={() => velg('hugr')}><Ikon navn="diff" storrelse={16} />Forslag</button>
        <button role="tab" aria-selected={panel === 'eksport'} onclick={() => velg('eksport')}><Ikon navn="eksport" storrelse={16} />Eksport</button>
      </div>
      <button class="ikonknapp" title="Om Cadifai 3D-CAD" aria-label="Om Cadifai 3D-CAD" onclick={om}><Ikon navn="info" /></button>
    </header>

    {#if vist.slag === 'eldre'}
      {const rev = $derived(vist.rev)}
      <div class="banner">
        <span>Du ser revisjon <span class="mono">{rev.kort}</span> fra {tid(rev.tid)}: «{rev.melding}». Den siste revisjonen er urørt.</span>
        <span class="rad">
          <button class="cadify-btn cadify-btn-secondary liten" disabled={!!opptatt} onclick={() => (tilbake = rev)}>Tilbakestill til denne</button>
          <button class="cadify-btn cadify-btn-noytral liten" disabled={!!opptatt} onclick={visSiste}>Tilbake til siste</button>
        </span>
      </div>
    {:else if vist.slag === 'forslag'}
      {const f = $derived(vist.forslag)}
      <div class="banner">
        <span>Du ser forslaget fra hugren{f.tittel ? `: «${f.tittel}»` : ''}. Det er en forhåndsvisning. Ingenting er endret i designet ditt før du godtar.</span>
        <span class="rad">
          <button class="cadify-btn cadify-btn-primary liten" disabled={!!opptatt} onclick={() => godta(f)}>Godta</button>
          <button class="cadify-btn cadify-btn-secondary liten" disabled={!!opptatt} onclick={() => forkast(f)}>Forkast</button>
          <button class="cadify-btn cadify-btn-noytral liten" disabled={!!opptatt} onclick={() => (diff = { fra: f.basis, til: f.hode!, forslag: f })}>Se endringene</button>
          <button class="cadify-btn cadify-btn-noytral liten" disabled={!!opptatt} onclick={visSiste}>Tilbake til mitt design</button>
        </span>
      </div>
    {/if}

    <div class={['kropp', drar && 'drar']} bind:this={kropp}>
      {#if harSamtale}
        <div class="samtalekolonne" hidden={!visSamtale} style:width="{bredde * 100}%"><Samtale {id} {startnr} skjul={byttSamtale} /></div>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
        <div
          class="skille"
          hidden={!visSamtale}
          role="separator"
          tabindex="0"
          aria-orientation="vertical"
          aria-label="Bredden på samtalen"
          aria-valuemin="18"
          aria-valuemax="60"
          aria-valuenow={Math.round(bredde * 100)}
          title="Dra for å endre bredden. Dobbeltklikk setter den tilbake."
          onpointerdown={startDra}
          ondblclick={() => settBredde(STANDARD)}
          onkeydown={skilletast}
        ></div>
      {/if}
      <div class="editor">
        <iframe bind:this={ramme} src="{meg.solidcraft.sti}index.html?embed=editor" title="3D-editor" allow="clipboard-read; clipboard-write; fullscreen"></iframe>
        {#if !editor}
          <div class="teppe">
            <img src="/flate/cadify-ikon.png" alt="" width="72" height="72" />
            <div class="produkt">Cadifai <span>3D-CAD</span></div>
            {#if last.feil}
              <p class="varsel feil">{last.feil}</p>
              <button class="cadify-btn cadify-btn-primary" onclick={() => location.reload()}>Prøv igjen</button>
            {:else}
              <div class={['framdrift', last.prosent === null && 'ukjent']} role="progressbar" aria-label="Laster 3D-motoren" aria-valuemin="0" aria-valuemax="100" aria-valuenow={last.prosent ?? undefined}>
                <div style:width="{last.prosent ?? 30}%"></div>
              </div>
              <p>{lasttekst}</p>
              <p class="liten-tekst dempet">Første gang lastes rundt 80 MB. Etterpå ligger motoren i nettleseren, og modellen tegnes på din egen maskin.</p>
            {/if}
          </div>
        {:else if opptatt}
          <div class="venter"><span class="snurr"></span>{opptatt}</div>
        {/if}
      </div>

      {#if panel}
        <aside aria-label="Panel">
          <div class="paneltopp">
            <h2>{panel === 'revisjoner' ? 'Revisjoner' : panel === 'hugr' ? 'Forslag' : 'Eksport'}</h2>
            <button class="ikonknapp" aria-label="Lukk panelet" onclick={() => (panel = null)}><Ikon navn="kryss" storrelse={16} /></button>
          </div>
          <div class="panelinnhold">
            {#if panel === 'revisjoner'}
              <Revisjoner {id} {revisjoner} {hode} vist={vistRev} klar={!!editor && !opptatt} {aapne} diff={(fra, til) => (diff = { fra, til })} tilbakestill={(rev) => (tilbake = rev)} />
            {:else if panel === 'hugr'}
              <Hugr
                {id}
                {hode}
                {ulagret}
                klar={!!editor && !opptatt}
                vist={vist.slag === 'forslag' ? vist.forslag.id : null}
                endret={forslagEndret}
                lagre={() => lagre()}
                diff={(f) => (diff = { fra: f.basis, til: f.hode!, forslag: f })}
                {forhandsvis}
                {godta}
                {forkast}
                eksportert={() => eksportEndret++}
              />
            {:else}
              <Eksport {id} {hode} {ulagret} endret={eksportEndret} />
            {/if}
          </div>
        </aside>
      {/if}
    </div>
  </div>
{/if}

{#if diff}
  <Diff {id} {revisjoner} fra={diff.fra} til={diff.til} forslag={diff.forslag} opptatt={!!opptatt} {godta} {forkast} lukk={() => (diff = null)} />
{/if}

{#if ulagretValg}
  <Dialog tittel="Du har ulagrede endringer" lukk={() => ulagretValg?.('avbryt')}>
    <p>Designet er endret siden den siste revisjonen. Vil du lagre endringene som en ny revisjon først?</p>
    <div class="rad knapper">
      <button class="cadify-btn cadify-btn-noytral" onclick={() => ulagretValg?.('avbryt')}>Avbryt</button>
      <button class="cadify-btn cadify-btn-secondary" onclick={() => ulagretValg?.('forkast')}>Forkast endringene</button>
      <button class="cadify-btn cadify-btn-primary" onclick={() => ulagretValg?.('lagre')}>Lagre</button>
    </div>
  </Dialog>
{/if}

{#if konflikt}
  <Dialog tittel="Prosjektet har en nyere revisjon" lukk={() => (konflikt = false)}>
    <p>Noen har lagret i prosjektet etter at du åpnet det, for eksempel i en annen fane. Lagrer du likevel, blir din utgave den nyeste revisjonen. Den andre ligger fortsatt i historikken, og du kan sammenligne dem under Revisjoner.</p>
    <div class="rad knapper">
      <button class="cadify-btn cadify-btn-noytral" onclick={() => (konflikt = false)}>Avbryt</button>
      <button class="cadify-btn cadify-btn-primary" onclick={() => ((konflikt = false), lagre(true))}>Lagre likevel</button>
    </div>
  </Dialog>
{/if}

{#if tilbake}
  <Dialog tittel="Tilbakestille designet?" lukk={() => (tilbake = null)}>
    <p>Designet settes tilbake til revisjon <span class="mono">{tilbake.kort}</span> fra {tid(tilbake.tid)}: «{tilbake.melding}».</p>
    <p>Det lages en ny revisjon med det gamle innholdet. Historikken skrives aldri om, så du kan angre ved å tilbakestille igjen.</p>
    <div class="rad knapper">
      <button class="cadify-btn cadify-btn-noytral" onclick={() => (tilbake = null)}>Avbryt</button>
      <button class="cadify-btn cadify-btn-primary" onclick={tilbakestill}>Tilbakestill</button>
    </div>
  </Dialog>
{/if}

{#if nyttNavn !== null}
  <Dialog tittel="Gi prosjektet nytt navn" lukk={() => (nyttNavn = null)}>
    <form onsubmit={giNavn}>
      <label class="ledetekst" for="prosjektnavn">Navn på prosjektet</label>
      <input id="prosjektnavn" class="felt" bind:value={nyttNavn} maxlength="120" {@attach fokus} />
      <div class="rad knapper">
        <button type="button" class="cadify-btn cadify-btn-noytral" onclick={() => (nyttNavn = null)}>Avbryt</button>
        <button class="cadify-btn cadify-btn-primary" disabled={!nyttNavn.trim()}>Lagre navnet</button>
      </div>
    </form>
  </Dialog>
{/if}

<style>
  .midt {
    height: 100%;
    display: grid;
    place-items: center;
    background: var(--cadify-flate);
  }
  .flate {
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--cadify-hvit);
  }
  .linje {
    flex: none;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--cadify-linje);
    min-height: 54px;
  }
  .ikon {
    width: 28px;
    height: 28px;
    flex: none;
  }
  .navn {
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: 0;
  }
  .navn strong {
    font-family: var(--cadify-font-heading);
    font-size: 15px;
    color: var(--cadify-navy);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 28vw;
  }
  .ikonknapp.liten {
    width: 26px;
    height: 26px;
  }
  .tilstand {
    color: var(--cadify-slate);
    padding-left: 10px;
    border-left: 1px solid var(--cadify-linje);
  }
  .fyll {
    flex: 1;
  }
  .melding {
    width: clamp(120px, 20vw, 280px);
    padding: 7px 10px;
    font-size: 13px;
  }
  .samtaleknapp {
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-knapp);
    flex: none;
  }
  .faner {
    display: flex;
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-knapp);
    overflow: hidden;
    flex: none;
  }
  .samtaleknapp,
  .faner button {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 12px;
    background: var(--cadify-hvit);
    color: var(--cadify-slate);
    font-family: var(--cadify-font-heading);
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.3px;
    text-transform: uppercase;
    cursor: pointer;
  }
  .faner button {
    border: none;
  }
  .faner button + button {
    border-left: 1px solid var(--cadify-linje);
  }
  .samtaleknapp:hover,
  .faner button:hover {
    background: var(--cadify-flate);
  }
  .samtaleknapp.paa,
  .faner button[aria-selected='true'] {
    background: var(--cadify-navy);
    color: var(--cadify-hvit);
  }
  .samtaleknapp:focus-visible,
  .faner button:focus-visible {
    outline: 2px solid var(--cadify-oransje);
    outline-offset: -2px;
  }
  .antall {
    font-family: var(--cadify-font-body);
    font-weight: 600;
    font-size: 11px;
    padding: 0 6px;
    border-radius: 9px;
    background: color-mix(in srgb, currentColor 14%, transparent);
  }
  .banner {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
    padding: 8px 14px;
    background: var(--cadify-flate);
    border-bottom: 1px solid var(--cadify-linje);
    border-left: 4px solid var(--cadify-gul);
    font-size: 13px;
  }
  .kropp {
    flex: 1;
    min-height: 0;
    display: flex;
    position: relative;
  }
  .samtalekolonne {
    flex: none;
    min-width: 260px;
  }
  .skille {
    flex: none;
    width: 7px;
    cursor: col-resize;
    background: var(--cadify-flate);
    border-left: 1px solid var(--cadify-linje);
    border-right: 1px solid var(--cadify-linje);
    touch-action: none;
  }
  .skille:hover,
  .skille:focus-visible,
  .drar .skille {
    background: var(--cadify-oransje);
    outline: none;
  }
  .samtalekolonne[hidden],
  .skille[hidden] {
    display: none;
  }
  /* Mens skillet dras, skal ikke rammene ta pekeren. */
  .drar :global(iframe) {
    pointer-events: none;
  }
  .editor {
    flex: 1;
    min-width: 0;
    position: relative;
    background: var(--cadify-navy);
  }
  iframe {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    border: 0;
    display: block;
  }
  .teppe {
    position: absolute;
    inset: 0;
    background: var(--cadify-hvit);
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 10px;
    text-align: center;
    padding: 24px;
  }
  .teppe p {
    margin: 0;
    max-width: 420px;
  }
  .produkt {
    font-family: var(--cadify-font-heading);
    font-weight: 700;
    font-size: 22px;
    color: var(--cadify-navy);
    margin-bottom: 14px;
  }
  .produkt span {
    color: var(--cadify-oransje);
  }
  .framdrift {
    width: min(340px, 70vw);
    height: 6px;
    background: var(--cadify-flate);
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-kort);
    overflow: hidden;
  }
  .framdrift div {
    height: 100%;
    background: var(--cadify-gradient);
    transition: width 0.2s;
  }
  .framdrift.ukjent div {
    animation: gli 1.2s ease-in-out infinite alternate;
  }
  @keyframes gli {
    from {
      margin-left: 0;
    }
    to {
      margin-left: 70%;
    }
  }
  .venter {
    position: absolute;
    left: 50%;
    top: 16px;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 10px;
    background: var(--cadify-hvit);
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-kort);
    padding: 8px 14px;
    font-size: 13px;
    box-shadow: 0 10px 30px color-mix(in srgb, var(--cadify-navy) 30%, transparent);
  }
  aside {
    flex: none;
    width: 400px;
    max-width: 100%;
    border-left: 1px solid var(--cadify-linje);
    display: flex;
    flex-direction: column;
    background: var(--cadify-hvit);
    min-height: 0;
  }
  .paneltopp {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 10px 10px 16px;
    border-bottom: 1px solid var(--cadify-linje);
  }
  .paneltopp h2 {
    margin: 0;
    font-size: 14px;
    text-transform: uppercase;
    letter-spacing: 0.5px;
  }
  .panelinnhold {
    flex: 1;
    overflow: auto;
    min-height: 0;
  }
  .knapper {
    justify-content: flex-end;
    margin-top: 20px;
  }
  @media (max-width: 1100px) {
    aside {
      position: absolute;
      top: 0;
      right: 0;
      bottom: 0;
      z-index: 5;
      box-shadow: -10px 0 30px color-mix(in srgb, var(--cadify-navy) 25%, transparent);
    }
    .melding {
      display: none;
    }
  }
  @media (max-width: 760px) {
    .ikon,
    .tilstand {
      display: none;
    }
    .faner button {
      font-size: 0;
      gap: 0;
      padding: 8px 10px;
    }
    .faner .antall {
      display: none;
    }
  }
</style>
