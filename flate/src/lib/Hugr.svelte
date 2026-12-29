<script lang="ts">
  // Forslagene på en egen gren (etappe 1). Kunden beskriver en jobb, hugren
  // arbeider på en egen gren og leverer et forslag. Godta og Forkast er
  // kundens knapper: hugren kan ikke endre designet selv.
  import { onMount, untrack } from 'svelte'
  import { api, feiltekst, hentMeg, type Forslag, type ForslagSvar, type Steg, visFeil } from './api'
  import { heltall, storrelse, tid } from './format'
  import { okt, si } from './tilstand.svelte'
  import Ikon from './Ikon.svelte'

  let {
    id,
    hode,
    ulagret,
    klar,
    vist,
    endret,
    lagre,
    diff,
    forhandsvis,
    godta,
    forkast,
    eksportert,
  }: {
    id: string
    hode: string | null
    ulagret: boolean
    klar: boolean
    /** Forslaget som vises i editoren nå. */
    vist: string | null
    endret: number
    lagre: () => Promise<boolean>
    diff: (f: Forslag) => void
    forhandsvis: (f: Forslag) => void
    godta: (f: Forslag) => void
    forkast: (f: Forslag) => void
    eksportert: () => void
  } = $props()

  let liste = $state<Forslag[] | null>(null)
  let detaljer = $state<Record<string, ForslagSvar>>({})
  let aapen = $state<string | null>(null)
  let oppdrag = $state('')
  let sender = $state(false)
  let feil = $state('')

  const hugr = $derived(okt.meg!.hugr)
  const iArbeid = $derived((liste ?? []).find((f) => f.status === 'venter' || f.status === 'arbeider') ?? null)
  const arbeidId = $derived(iArbeid?.id ?? null)
  const brukt = $derived(hugr.tokens_tak > 0 ? Math.min(100, (hugr.tokens_brukt / hugr.tokens_tak) * 100) : 0)

  const eksempler = ['Lag en variant som er 20 mm lengre.', 'Halver høyden og vis meg resultatet.', 'Eksporter STEP til produksjon.']

  const status: Record<Forslag['status'], { prikk: string; tekst: string }> = {
    venter: { prikk: 'cadify-prikk-gul', tekst: 'I kø' },
    arbeider: { prikk: 'cadify-prikk-gul', tekst: 'Hugren arbeider' },
    klart: { prikk: 'cadify-prikk-gul', tekst: 'Venter på deg' },
    uten_endring: { prikk: '', tekst: 'Ingen endring' },
    feilet: { prikk: 'cadify-prikk-roed', tekst: 'Feilet' },
    stoppet: { prikk: 'cadify-prikk-roed', tekst: 'Stoppet' },
    godtatt: { prikk: 'cadify-prikk-groenn', tekst: 'Godtatt' },
    forkastet: { prikk: '', tekst: 'Forkastet' },
  }

  async function hent(aapneNyeste = false) {
    try {
      const svar = await api<{ forslag: Forslag[] }>(`/api/prosjekter/${id}/forslag`)
      liste = svar.forslag
      feil = ''
      if (aapneNyeste && !aapen && liste.length && liste[0].status !== 'forkastet' && liste[0].status !== 'godtatt') aapen = liste[0].id
    } catch (e) {
      feil = feiltekst(e)
    }
  }

  async function hentEtt(fid: string): Promise<ForslagSvar | null> {
    try {
      const svar = await api<ForslagSvar>(`/api/prosjekter/${id}/forslag/${fid}`)
      detaljer[fid] = svar
      if (liste) {
        const i = liste.findIndex((f) => f.id === fid)
        if (i >= 0) liste[i] = svar.forslag
      }
      return svar
    } catch {
      return null
    }
  }

  onMount(() => {
    hent(true)
  })

  // Arbeidsflaten har godtatt eller forkastet noe.
  $effect(() => {
    if (endret === 0) return
    untrack(() => {
      hent()
      if (aapen) hentEtt(aapen)
      hentMeg().catch(() => {})
    })
  })

  // Det åpne forslaget hentes med stegene sine.
  $effect(() => {
    const fid = aapen
    if (fid) untrack(() => hentEtt(fid))
  })

  // Mens hugren arbeider, følges jobben.
  $effect(() => {
    const fid = arbeidId
    if (!fid) return
    const klokke = setInterval(async () => {
      const svar = await hentEtt(fid)
      if (svar && svar.forslag.status !== 'venter' && svar.forslag.status !== 'arbeider') {
        const s = svar.forslag.status
        si(s === 'klart' ? 'Hugren har et forslag klart.' : s === 'uten_endring' ? 'Hugren er ferdig, uten endringer i designet.' : (svar.forslag.feil ?? 'Jobben ble ikke fullført.'), s === 'klart' ? 'ok' : s === 'uten_endring' ? 'info' : 'feil')
        if (svar.eksporter.length) eksportert()
        hentMeg().catch(() => {})
      }
    }, 1200)
    return () => clearInterval(klokke)
  })

  async function send() {
    const tekst = oppdrag.trim()
    if (sender || tekst.length < 3) return
    sender = true
    try {
      if (ulagret && !(await lagre())) return
      const svar = await api<{ forslag: Forslag }>(`/api/prosjekter/${id}/forslag`, { json: { oppdrag: tekst } })
      oppdrag = ''
      liste = [svar.forslag, ...(liste ?? [])]
      aapen = svar.forslag.id
    } catch (e) {
      visFeil(e)
    } finally {
      sender = false
    }
  }

  async function stopp(f: Forslag) {
    try {
      await api(`/api/prosjekter/${id}/forslag/${f.id}/stopp`, { json: {} })
      si('Hugren er bedt om å stoppe.', 'info')
    } catch (e) {
      visFeil(e)
    }
  }

  const visninger: Record<string, string> = { iso: 'skrått forfra', front: 'forfra', back: 'bakfra', top: 'ovenfra', bottom: 'nedenfra', left: 'fra venstre', right: 'fra høyre' }

  /** Ett steg i ord. Tjeneren skriver stegene (`mcp.rs`). */
  function stegtekst(s: Steg): { tittel: string; linjer: string[] } {
    const r = s.resultat
    const a = s.argumenter ?? {}
    const feilen = typeof r === 'string' ? [r] : []
    switch (s.navn) {
      case 'les_design':
        return { tittel: 'Leste designet', linjer: s.ok ? [`${r?.parametre ?? 0} parametere, ${r?.legemer ?? 0} legemer, ${heltall(r?.volum_mm3)} mm³`] : feilen }
      case 'endre_parameter':
        if (!s.ok) return { tittel: `Prøvde å sette ${a.navn} til ${a.uttrykk}`, linjer: feilen }
        return { tittel: 'Endret en parameter', linjer: endringer(r) }
      case 'lag_variant':
        if (!s.ok) return { tittel: `Prøvde å lage varianten «${a.navn}»`, linjer: feilen }
        return { tittel: `Laget varianten «${r?.variant ?? a.navn}»`, linjer: endringer(r) }
      case 'bilde':
        return { tittel: `Tok et bilde ${visninger[r?.visning ?? a.visning ?? 'iso'] ?? ''}`.trim(), linjer: s.ok ? [] : feilen }
      case 'eksporter_step':
        if (!s.ok) return { tittel: 'Prøvde å eksportere STEP', linjer: feilen }
        return {
          tittel: r?.produksjonsklar ? 'Eksporterte STEP: produksjonsklar' : 'Eksporterte STEP: ikke produksjonsklar',
          linjer: [`OpenCascade: ${r?.occt?.solider ?? '–'} legemer, ${r?.occt?.flater ?? '–'} flater, ${heltall(r?.occt?.volum_mm3)} mm³ · ${storrelse(r?.bytes ?? 0)}`, ...((r?.avvik as string[]) ?? [])],
        }
      default:
        return { tittel: s.navn ?? 'Ukjent verktøy', linjer: feilen }
    }
  }
  function endringer(r: any): string[] {
    const ut: string[] = ((r?.endret as any[]) ?? []).map((e) => `${e.navn}: ${e.fra} → ${e.til}`)
    if (r?.volum_mm3) ut.push(`Volum: ${heltall(r.volum_mm3.fra)} → ${heltall(r.volum_mm3.til)} mm³`)
    return ut
  }
</script>

<div class="panel">
  <form
    class="skriv"
    onsubmit={(e) => {
      e.preventDefault()
      send()
    }}
  >
    {#if !hugr.klar}
      <div class="varsel feil">Hugren er ikke koblet til modelltjenesten ennå. Editoren, revisjonene og eksporten virker som normalt.</div>
    {:else if !hode && !ulagret}
      <div class="varsel">Lag noe i editoren og lagre først. Hugren arbeider ut fra den siste revisjonen.</div>
    {:else}
      <label class="ledetekst" for="oppdrag">Gi hugren en jobb</label>
      <textarea
        id="oppdrag"
        class="felt"
        rows="3"
        maxlength="4000"
        placeholder="Beskriv hva du vil ha, med mål. For eksempel: Lag en variant der lengden er 120 mm, og eksporter STEP."
        bind:value={oppdrag}
        disabled={!!iArbeid}
        onkeydown={(e) => (e.ctrlKey || e.metaKey) && e.key === 'Enter' && send()}
      ></textarea>
      {#if !oppdrag && !iArbeid}
        <div class="eksempler">
          {#each eksempler as e}
            <button type="button" onclick={() => (oppdrag = e)}>{e}</button>
          {/each}
        </div>
      {/if}
      {#if ulagret}
        <p class="liten-tekst dempet">Du har ulagrede endringer. Hugren ser bare det som er lagret, så designet lagres først.</p>
      {/if}
      <div class="rad send">
        <span class="liten-tekst dempet">{iArbeid ? 'Én jobb om gangen per prosjekt.' : 'Hugren endrer parametere, tar bilder og eksporterer STEP.'}</span>
        <button class="cadify-btn cadify-btn-primary liten" disabled={sender || !!iArbeid || !klar || oppdrag.trim().length < 3}>
          <Ikon navn="send" storrelse={14} />{ulagret ? 'Lagre og send' : 'Send'}
        </button>
      </div>
    {/if}
  </form>

  {#if feil}
    <div class="varsel feil inni">{feil}</div>
  {:else if liste === null}
    <div class="inni"><span class="snurr"></span></div>
  {:else if liste.length === 0}
    <div class="tom">
      <Ikon navn="hugr" storrelse={36} />
      <p><strong>Ingen forslag ennå</strong></p>
      <p>Hugren arbeider på en kopi av designet og leverer et forslag. Du ser endringene og bildene, og bestemmer selv om det skal godtas.</p>
    </div>
  {:else}
    <ul>
      {#each liste as f (f.id)}
        {const d = $derived(detaljer[f.id])}
        {const s = $derived(status[f.status])}
        {const arbeider = $derived(f.status === 'venter' || f.status === 'arbeider')}
        <li class={{ aapen: aapen === f.id, vises: vist === f.id }}>
          <button class="hode" onclick={() => (aapen = aapen === f.id ? null : f.id)} aria-expanded={aapen === f.id}>
            <span class="tittel">{f.tittel || f.oppdrag}</span>
            <span class="tilstand">
              {#if arbeider}<span class="snurr"></span>{:else}<span class="cadify-prikk {s.prikk}"></span>{/if}
              {s.tekst}
            </span>
            <span class="dempet liten-tekst">{f.bestilt_av_navn} · {tid(f.opprettet)}</span>
          </button>

          {#if aapen === f.id}
            <div class="inn">
              <blockquote>{f.oppdrag}</blockquote>

              {#if f.steg.length}
                <ol class="steg">
                  {#each f.steg as steg}
                    {#if steg.slag === 'tekst'}
                      <li class="sagt">{steg.tekst}</li>
                    {:else}
                      {const t = $derived(stegtekst(steg))}
                      <li class={{ feil: !steg.ok }}>
                        <span class="merk"><Ikon navn={steg.ok ? 'hake' : 'kryss'} storrelse={14} /></span>
                        <div>
                          <div class="stegtittel">{t.tittel}</div>
                          {#each t.linjer as l}<div class="liten-tekst dempet linje">{l}</div>{/each}
                          {#if steg.navn === 'bilde' && steg.ok && steg.revisjon}
                            <img class="stegbilde" src="/api/prosjekter/{id}/bilde/{steg.revisjon}?visning={steg.resultat?.visning ?? 'iso'}&b=640" alt="Bildet hugren tok" loading="lazy" />
                          {/if}
                          {#if steg.navn === 'eksporter_step' && steg.ok && steg.resultat?.eksport}
                            <a class="lenkeknapp" href="/api/prosjekter/{id}/eksporter/{steg.resultat.eksport}/fil" download>Last ned STEP</a>
                          {/if}
                        </div>
                      </li>
                    {/if}
                  {/each}
                </ol>
              {/if}

              {#if arbeider}
                <div class="rad arbeid">
                  <span class="liten-tekst dempet">{f.status === 'venter' ? 'Venter på plass i køen.' : 'Hugren arbeider. Du kan modellere videre imens.'}</span>
                  <button class="cadify-btn cadify-btn-noytral liten" onclick={() => stopp(f)}><Ikon navn="stopp" storrelse={14} />Stopp</button>
                </div>
              {/if}

              {#if f.svar}
                <div class="svar">
                  <div class="ledetekst">Svar fra hugren</div>
                  <p>{f.svar}</p>
                </div>
              {/if}
              {#if f.feil}
                <div class="varsel feil">{f.feil}</div>
              {/if}

              {#if f.status === 'klart'}
                {#if d?.hovedgren_flyttet}
                  <p class="varsel">Designet ditt er endret etter at forslaget ble laget. Godtar du, flettes de to sammen.</p>
                {/if}
                <div class="rad knapper">
                  <button class="cadify-btn cadify-btn-primary liten" disabled={!klar} onclick={() => godta(f)}>Godta</button>
                  <button class="cadify-btn cadify-btn-secondary liten" disabled={!klar} onclick={() => forkast(f)}>Forkast</button>
                  <button class="cadify-btn cadify-btn-noytral liten" onclick={() => diff(f)}><Ikon navn="diff" storrelse={14} />Se endringene</button>
                  <button class="cadify-btn cadify-btn-noytral liten" disabled={!klar || vist === f.id} onclick={() => forhandsvis(f)}><Ikon navn="kube" storrelse={14} />Vis i 3D</button>
                </div>
              {:else if f.status === 'godtatt' && f.flettet}
                <p class="liten-tekst dempet">Godtatt {tid(f.avgjort)}. Ligger som revisjon <span class="mono">{f.flettet.slice(0, 8)}</span>.</p>
              {:else if f.status === 'uten_endring' || f.status === 'feilet' || f.status === 'stoppet'}
                <div class="rad knapper">
                  <button class="cadify-btn cadify-btn-noytral liten" disabled={!klar} onclick={() => forkast(f)}>Rydd bort</button>
                  <button class="lenkeknapp" onclick={() => (oppdrag = f.oppdrag)}>Bruk oppdraget på nytt</button>
                </div>
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  <footer>
    <div class="liten-tekst dempet">Brukt denne måneden: {heltall(hugr.tokens_brukt)} av {heltall(hugr.tokens_tak)} tokens</div>
    <div class="maaler" role="progressbar" aria-label="Forbruk denne måneden" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(brukt)}><div style:width="{brukt}%"></div></div>
    <a class="liten-tekst" href="#/forbruk">Se forbruket</a>
  </footer>
</div>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    min-height: 100%;
  }
  .skriv {
    padding: 14px 16px;
    border-bottom: 1px solid var(--cadify-linje);
    background: var(--cadify-flate);
  }
  textarea {
    resize: vertical;
    min-height: 76px;
    display: block;
    font-size: 14px;
    line-height: 1.45;
  }
  .eksempler {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 8px;
  }
  .eksempler button {
    border: 1px solid var(--cadify-linje);
    background: var(--cadify-hvit);
    border-radius: var(--cadify-radius-knapp);
    padding: 4px 8px;
    font-size: 12px;
    cursor: pointer;
    color: var(--cadify-slate);
    text-align: left;
  }
  .eksempler button:hover {
    border-color: var(--cadify-oransje);
    color: var(--cadify-navy);
  }
  .skriv p {
    margin: 8px 0 0;
  }
  .send {
    justify-content: space-between;
    margin-top: 10px;
    flex-wrap: nowrap;
  }
  .inni {
    margin: 16px;
  }
  .tom {
    padding: 36px 28px;
    text-align: center;
    color: var(--cadify-blaagraa);
  }
  .tom p {
    margin: 8px 0 0;
    color: var(--cadify-slate);
    font-size: 14px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    flex: 1;
  }
  ul > li {
    border-bottom: 1px solid var(--cadify-linje);
    border-left: 3px solid transparent;
  }
  ul > li.vises {
    border-left-color: var(--cadify-oransje);
  }
  .hode {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 2px 10px;
    width: 100%;
    padding: 12px 16px;
    border: none;
    background: none;
    text-align: left;
    cursor: pointer;
  }
  .hode:hover,
  li.aapen > .hode {
    background: var(--cadify-flate);
  }
  .hode:focus-visible {
    outline: 2px solid var(--cadify-oransje);
    outline-offset: -2px;
  }
  .tittel {
    font-weight: 600;
    color: var(--cadify-navy);
    font-size: 14px;
    line-height: 1.35;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .hode .dempet {
    grid-column: 1 / -1;
  }
  .inn {
    padding: 4px 16px 16px;
    display: grid;
    gap: 12px;
  }
  blockquote {
    margin: 0;
    padding: 8px 12px;
    border-left: 3px solid var(--cadify-linje);
    font-size: 13px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .steg {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .steg li {
    display: flex;
    gap: 8px;
    font-size: 13px;
  }
  .steg .sagt {
    display: block;
    font-style: italic;
    color: var(--cadify-blaagraa);
    padding-left: 28px;
  }
  .merk {
    flex: none;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--cadify-groenn);
    color: var(--cadify-hvit);
    margin-top: 1px;
  }
  .steg li.feil .merk {
    background: var(--cadify-roed);
  }
  .steg li > div {
    min-width: 0;
    flex: 1;
  }
  .stegtittel {
    font-weight: 600;
    color: var(--cadify-navy);
  }
  .linje {
    overflow-wrap: anywhere;
  }
  .stegbilde {
    display: block;
    width: 100%;
    aspect-ratio: 4 / 3;
    object-fit: contain;
    background: var(--cadify-flate);
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-kort);
    margin-top: 6px;
  }
  .arbeid {
    justify-content: space-between;
    flex-wrap: nowrap;
  }
  .svar {
    background: var(--cadify-flate);
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-kort);
    padding: 10px 12px;
  }
  .svar p {
    margin: 0;
    font-size: 14px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .svar .ledetekst {
    margin-bottom: 4px;
  }
  .inn > p {
    margin: 0;
  }
  .knapper {
    gap: 8px;
  }
  footer {
    padding: 12px 16px;
    border-top: 1px solid var(--cadify-linje);
    display: grid;
    gap: 6px;
  }
  .maaler {
    height: 4px;
    background: var(--cadify-flate);
    border-radius: var(--cadify-radius-kort);
    overflow: hidden;
  }
  .maaler div {
    height: 100%;
    background: var(--cadify-blaagraa);
  }
</style>
