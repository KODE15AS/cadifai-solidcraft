<script lang="ts">
  // Samtalen med agentene, til venstre for editoren: Zoo Code i
  // kontaktens egen code-server (`/ide/`), med en linje over. Lista over
  // samtaler viser også dem kollegaene har hatt om prosjektet. De kan
  // leses, og bare kontakten selv kan fortsette eller slette sine.
  import { onMount } from 'svelte'
  import { api, feiltekst, visFeil, type Samtale, type Samtaleinnslag } from './api'
  import { merkBruk } from './bro'
  import { heltall, tid, usd } from './format'
  import { okt, si } from './tilstand.svelte'
  import Dialog from './Dialog.svelte'
  import Ikon from './Ikon.svelte'

  let { id, startnr, skjul }: { id: string; /** Teller opp når økten på tjeneren må startes på nytt. */ startnr: number; skjul: () => void } = $props()

  let sti = $state('')
  let feil = $state('')
  let ramme = $state<HTMLIFrameElement>()
  let aapen = $state(false)
  let liste = $state<Samtale[] | null>(null)
  let leser = $state<{ samtale: Samtale; meldinger: Samtaleinnslag[] } | null>(null)
  let slettes = $state<Samtale | null>(null)
  let opptatt = $state(false)

  async function start() {
    feil = ''
    try {
      const svar = await api<{ sti: string }>('/api/samtale/start', { json: {} })
      // Den samme adressen på nytt laster ikke rammen, så den tømmes først.
      sti = ''
      await Promise.resolve()
      sti = svar.sti
    } catch (e) {
      feil = feiltekst(e)
    }
  }

  $effect(() => {
    void startnr
    start()
  })

  // Code-serveren og Zoo Code tar fokus når de er lastet, og når en agent
  // svarer. Var det ikke kunden som gikk til samtalen, gis fokus tilbake,
  // så tastetrykk i editoren ikke havner i samtalen.
  let over = false
  let sisteTab = 0
  onMount(() => {
    let hadde: HTMLElement | null = null
    const inn = (e: FocusEvent) => {
      if (e.target instanceof HTMLElement && e.target !== ramme) hadde = e.target
    }
    const tast = (e: KeyboardEvent) => {
      if (e.key === 'Tab') sisteTab = Date.now()
    }
    const ut = () =>
      setTimeout(() => {
        if (!ramme || document.activeElement !== ramme) return
        if (over || Date.now() - sisteTab < 500) return merkBruk()
        if (hadde?.isConnected) hadde.focus({ preventScroll: true })
      })
    document.addEventListener('focusin', inn)
    document.addEventListener('keydown', tast, true)
    addEventListener('blur', ut)
    return () => {
      document.removeEventListener('focusin', inn)
      document.removeEventListener('keydown', tast, true)
      removeEventListener('blur', ut)
    }
  })

  async function hent() {
    try {
      liste = (await api<{ samtaler: Samtale[] }>(`/api/prosjekter/${id}/samtaler`)).samtaler
    } catch (e) {
      visFeil(e)
    }
  }

  function bytt() {
    aapen = !aapen
    leser = null
    if (aapen) hent()
  }

  async function gjor(f: () => Promise<unknown>) {
    if (opptatt) return
    opptatt = true
    try {
      await f()
    } catch (e) {
      visFeil(e)
    } finally {
      opptatt = false
    }
  }

  const ny = () =>
    gjor(async () => {
      await api('/api/samtale/ny', { json: {} })
      aapen = false
    })
  const fortsett = (s: Samtale) =>
    gjor(async () => {
      if (!s.vises) await api(`/api/prosjekter/${id}/samtaler/${s.id}/aapne`, { json: {} })
      aapen = false
    })
  const les = (s: Samtale) => gjor(async () => (leser = await api(`/api/prosjekter/${id}/innsyn/${s.kontakt}/${s.id}`)))
  const slett = (s: Samtale) =>
    gjor(async () => {
      slettes = null
      await api(`/api/prosjekter/${id}/samtaler/${s.id}`, { method: 'DELETE' })
      si('Samtalen er slettet.', 'info')
      await hent()
    })
</script>

<section class="samtale" aria-label="Samtalen med agentene" onpointerenter={() => (over = true)} onpointerleave={() => (over = false)} data-test="samtale">
  <div class="topp">
    <h2>Agenter</h2>
    <button class="lenkeknapp" disabled={opptatt || !sti} onclick={ny}>Ny samtale</button>
    <button class="lenkeknapp" aria-expanded={aapen} onclick={bytt}>Samtaler</button>
    <span class="fyll"></span>
    <button class="ikonknapp" aria-label="Skjul samtalen" title="Skjul samtalen" onclick={skjul}><Ikon navn="kryss" storrelse={16} /></button>
  </div>

  {#if !okt.meg!.hugr.klar}
    <div class="varsel feil inni">Agentene er ikke koblet til modelltjenesten ennå. Editoren virker som normalt.</div>
  {/if}

  <div class="kropp">
    {#if feil}
      <div class="inni">
        <p class="varsel feil">{feil}</p>
        <button class="cadify-btn cadify-btn-noytral liten" onclick={start}>Prøv igjen</button>
      </div>
    {:else if sti}
      <iframe bind:this={ramme} src={sti} title="Samtalen med agentene" allow="clipboard-read; clipboard-write"></iframe>
    {:else}
      <p class="inni dempet"><span class="snurr"></span> Starter samtalen</p>
    {/if}

    {#if aapen}
      <!-- Over rammen, som blir stående: en lukket ramme stopper agenten. -->
      <div class="over">
        {#if leser}
          <div class="lesetopp">
            <button class="ikonknapp" aria-label="Tilbake til samtalene" onclick={() => (leser = null)}><Ikon navn="tilbake" /></button>
            <div>
              <strong>{leser.samtale.tittel || 'Uten tittel'}</strong>
              <div class="liten-tekst dempet">{leser.samtale.kontakt_navn} · {tid(leser.samtale.sist_brukt)} · bare til lesing</div>
            </div>
          </div>
          <ol class="utskrift" data-test="utskrift">
            {#each leser.meldinger as m}
              <li class={m.slag === 'verktoy' ? 'verktoy' : m.hvem}>
                {#if m.slag === 'verktoy'}
                  <span class="mono">{m.tekst}</span>
                {:else}
                  <div class="ledetekst">{m.hvem === 'kunde' ? leser.samtale.kontakt_navn : m.hvem === 'oppdrag' ? `Oppdrag til ${m.agent}` : m.agent}</div>
                  <p>{m.tekst}</p>
                {/if}
              </li>
            {:else}
              <li class="dempet">Samtalen er tom.</li>
            {/each}
          </ol>
        {:else if liste === null}
          <p class="inni"><span class="snurr"></span></p>
        {:else}
          <p class="liten-tekst dempet delt">Alle i firmaet kan lese samtalene om prosjektet.</p>
          <ul data-test="samtaleliste">
            {#each liste as s (s.kontakt + s.id)}
              <li class={{ vises: s.vises }}>
                <button class="om" onclick={() => (s.min ? fortsett(s) : les(s))}>
                  <strong>{s.tittel || 'Uten tittel'}</strong>
                  <span class="liten-tekst dempet">{s.min ? 'Du' : s.kontakt_navn} · {tid(s.sist_brukt)}{s.vises ? ' · vises nå' : ''}</span>
                  <span class="liten-tekst dempet">{heltall(s.tokens)} tokens{s.kostnad_usd != null ? ` · ${usd(s.kostnad_usd)}` : ''}</span>
                </button>
                {#if s.min}
                  <button class="ikonknapp" aria-label="Slett samtalen" title="Slett samtalen" onclick={() => (slettes = s)}><Ikon navn="soppel" storrelse={16} /></button>
                {/if}
              </li>
            {:else}
              <li class="tom dempet">Ingen samtaler om dette prosjektet ennå.</li>
            {/each}
          </ul>
        {/if}
      </div>
    {/if}
  </div>
</section>

{#if slettes}
  <Dialog tittel="Slette samtalen?" lukk={() => (slettes = null)}>
    <p>«{slettes.tittel || 'Uten tittel'}» slettes for godt, også for kollegaene dine. Designet endres ikke.</p>
    <div class="rad knapper">
      <button class="cadify-btn cadify-btn-noytral" onclick={() => (slettes = null)}>Avbryt</button>
      <button class="cadify-btn cadify-btn-primary" onclick={() => slett(slettes!)}>Slett</button>
    </div>
  </Dialog>
{/if}

<style>
  .samtale {
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--cadify-hvit);
  }
  .topp {
    flex: none;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 6px 8px 6px 14px;
    border-bottom: 1px solid var(--cadify-linje);
  }
  .topp h2 {
    margin: 0;
    font-size: 14px;
    text-transform: uppercase;
    letter-spacing: 0.5px;
  }
  .fyll {
    flex: 1;
  }
  .kropp {
    flex: 1;
    min-height: 0;
    position: relative;
  }
  iframe {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    border: 0;
    display: block;
  }
  .inni {
    margin: 14px;
  }
  .over {
    position: absolute;
    inset: 0;
    overflow: auto;
    background: var(--cadify-hvit);
  }
  ul,
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  ul > li {
    display: flex;
    align-items: center;
    padding-right: 8px;
    border-bottom: 1px solid var(--cadify-linje);
    border-left: 3px solid transparent;
  }
  ul > li.vises {
    border-left-color: var(--cadify-oransje);
  }
  ul > li:hover {
    background: var(--cadify-flate);
  }
  .delt {
    margin: 0;
    padding: 8px 14px;
    border-bottom: 1px solid var(--cadify-linje);
  }
  .tom {
    padding: 20px 14px;
  }
  .om {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 2px;
    padding: 10px 14px;
    border: none;
    background: none;
    text-align: left;
    cursor: pointer;
  }
  .om:focus-visible {
    outline: 2px solid var(--cadify-oransje);
    outline-offset: -2px;
  }
  .om strong {
    color: var(--cadify-navy);
    font-size: 14px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .lesetopp {
    position: sticky;
    top: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px;
    background: var(--cadify-hvit);
    border-bottom: 1px solid var(--cadify-linje);
  }
  .utskrift {
    padding: 14px;
    display: grid;
    gap: 12px;
  }
  .utskrift p {
    margin: 0;
    font-size: 14px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .utskrift .kunde {
    background: var(--cadify-flate);
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-kort);
    padding: 10px 12px;
  }
  .utskrift .oppdrag,
  .utskrift .verktoy {
    border-left: 3px solid var(--cadify-linje);
    padding-left: 10px;
    color: var(--cadify-blaagraa);
    overflow-wrap: anywhere;
  }
  .knapper {
    justify-content: flex-end;
    margin-top: 20px;
  }
</style>
