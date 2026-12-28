<script lang="ts">
  import { onMount } from 'svelte'
  import { api, feiltekst, type Prosjekt, visFeil } from './api'
  import { tid } from './format'
  import { okt, si } from './tilstand.svelte'
  import Dialog from './Dialog.svelte'
  import Ikon from './Ikon.svelte'

  let prosjekter = $state<Prosjekt[] | null>(null)
  let feil = $state('')
  let sok = $state('')
  let ny = $state(false)
  let navn = $state('')
  let opptatt = $state(false)
  let endres = $state<Prosjekt | null>(null)
  let slettes = $state<Prosjekt | null>(null)

  const viste = $derived((prosjekter ?? []).filter((p) => p.navn.toLowerCase().includes(sok.trim().toLowerCase())))

  async function hent() {
    try {
      const svar = await api<{ prosjekter: Prosjekt[] }>('/api/prosjekter')
      prosjekter = svar.prosjekter
      feil = ''
    } catch (e) {
      feil = feiltekst(e)
    }
  }
  onMount(hent)

  async function opprett(e: SubmitEvent) {
    e.preventDefault()
    if (opptatt || !navn.trim()) return
    opptatt = true
    try {
      const svar = await api<{ prosjekt: Prosjekt }>('/api/prosjekter', { json: { navn } })
      location.hash = `#/p/${svar.prosjekt.id}`
    } catch (e) {
      visFeil(e)
    } finally {
      opptatt = false
    }
  }

  async function giNavn(e: SubmitEvent) {
    e.preventDefault()
    if (!endres || opptatt || !navn.trim()) return
    opptatt = true
    try {
      await api(`/api/prosjekter/${endres.id}`, { method: 'PATCH', json: { navn } })
      endres = null
      await hent()
    } catch (e) {
      visFeil(e)
    } finally {
      opptatt = false
    }
  }

  async function slett() {
    if (!slettes || opptatt) return
    opptatt = true
    try {
      await api(`/api/prosjekter/${slettes.id}`, { method: 'DELETE' })
      si(`«${slettes.navn}» er tatt ut av lista.`)
      slettes = null
      await hent()
    } catch (e) {
      visFeil(e)
    } finally {
      opptatt = false
    }
  }

  const fokus = (el: HTMLInputElement) => {
    el.focus()
    el.select()
  }
</script>

<div class="topp">
  <div>
    <div class="cadify-kicker">{okt.meg?.firma?.navn}</div>
    <h1>Prosjekter</h1>
  </div>
  <div class="rad">
    {#if (prosjekter?.length ?? 0) > 6}
      <input class="felt sok" type="search" placeholder="Søk i prosjektene" bind:value={sok} aria-label="Søk i prosjektene" />
    {/if}
    <button class="cadify-btn cadify-btn-primary" onclick={() => ((navn = ''), (ny = true))}><Ikon navn="pluss" storrelse={16} />Nytt prosjekt</button>
  </div>
</div>

{#if feil}
  <div class="varsel feil">{feil} <button class="lenkeknapp" onclick={hent}>Prøv igjen</button></div>
{:else if prosjekter === null}
  <span class="snurr"></span>
{:else if prosjekter.length === 0}
  <div class="tom cadify-card">
    <Ikon navn="kube" storrelse={44} />
    <h2>Ingen prosjekter ennå</h2>
    <p>Et prosjekt er ett design med hele historikken sin. Hver lagring blir en revisjon du kan sammenligne med og gå tilbake til.</p>
    <button class="cadify-btn cadify-btn-primary" onclick={() => ((navn = ''), (ny = true))}>Lag det første prosjektet</button>
  </div>
{:else}
  <div class="rutenett">
    {#each viste as p (p.id)}
      <article class="kort">
        <a class="bilde" href="#/p/{p.id}" aria-label="Åpne {p.navn}">
          {#if p.hode}
            <img src="/api/prosjekter/{p.id}/bilde/{p.hode}?b=640" alt="" loading="lazy" />
          {:else}
            <span class="uten"><Ikon navn="kube" storrelse={40} /><small>Tomt design</small></span>
          {/if}
        </a>
        <div class="tekst">
          <a class="navn" href="#/p/{p.id}">{p.navn}</a>
          <div class="dempet liten-tekst">Endret {tid(p.endret)} · {p.opprettet_av_navn}</div>
        </div>
        <div class="valg">
          <button class="ikonknapp" title="Gi nytt navn" aria-label="Gi {p.navn} nytt navn" onclick={() => ((navn = p.navn), (endres = p))}><Ikon navn="blyant" storrelse={16} /></button>
          <button class="ikonknapp" title="Slett" aria-label="Slett {p.navn}" onclick={() => (slettes = p)}><Ikon navn="soppel" storrelse={16} /></button>
        </div>
      </article>
    {/each}
  </div>
  {#if viste.length === 0}
    <p class="dempet">Ingen prosjekter heter noe med «{sok}».</p>
  {/if}
{/if}

{#if ny}
  <Dialog tittel="Nytt prosjekt" lukk={() => (ny = false)}>
    <form onsubmit={opprett}>
      <label class="ledetekst" for="nytt-navn">Navn på prosjektet</label>
      <input id="nytt-navn" class="felt" bind:value={navn} maxlength="120" placeholder="For eksempel Brakett til føring" {@attach fokus} />
      <p class="dempet liten-tekst">Prosjektet får sin egen historikk. Du begynner med et tomt design.</p>
      <div class="rad knapper">
        <button type="button" class="cadify-btn cadify-btn-noytral" onclick={() => (ny = false)}>Avbryt</button>
        <button class="cadify-btn cadify-btn-primary" disabled={opptatt || !navn.trim()}>Opprett og åpne</button>
      </div>
    </form>
  </Dialog>
{/if}

{#if endres}
  <Dialog tittel="Gi prosjektet nytt navn" lukk={() => (endres = null)}>
    <form onsubmit={giNavn}>
      <label class="ledetekst" for="endre-navn">Navn på prosjektet</label>
      <input id="endre-navn" class="felt" bind:value={navn} maxlength="120" {@attach fokus} />
      <div class="rad knapper">
        <button type="button" class="cadify-btn cadify-btn-noytral" onclick={() => (endres = null)}>Avbryt</button>
        <button class="cadify-btn cadify-btn-primary" disabled={opptatt || !navn.trim()}>Lagre navnet</button>
      </div>
    </form>
  </Dialog>
{/if}

{#if slettes}
  <Dialog tittel="Slette prosjektet?" lukk={() => (slettes = null)}>
    <p>«{slettes.navn}» tas ut av lista for alle i firmaet. Revisjonene blir liggende på tjeneren og kan hentes fram igjen av drift.</p>
    <div class="rad knapper">
      <button class="cadify-btn cadify-btn-noytral" onclick={() => (slettes = null)}>Avbryt</button>
      <button class="cadify-btn cadify-btn-primary" disabled={opptatt} onclick={slett}>Slett prosjektet</button>
    </div>
  </Dialog>
{/if}

<style>
  .topp {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 20px;
    flex-wrap: wrap;
    margin-bottom: 28px;
  }
  h1 {
    margin: 2px 0 0;
    font-size: 28px;
  }
  .sok {
    width: 240px;
  }
  .rutenett {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 20px;
  }
  .kort {
    position: relative;
    background: var(--cadify-hvit);
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-kort);
    overflow: hidden;
    transition:
      transform 0.2s,
      box-shadow 0.2s,
      border-color 0.2s;
  }
  .kort:hover,
  .kort:focus-within {
    transform: translateY(-3px);
    border-color: var(--cadify-oransje);
    box-shadow: 0 10px 30px color-mix(in srgb, var(--cadify-slate) 18%, transparent);
  }
  .bilde {
    display: block;
    aspect-ratio: 4 / 3;
    background: var(--cadify-flate);
    border-bottom: 1px solid var(--cadify-linje);
  }
  .bilde img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .uten {
    height: 100%;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 6px;
    color: var(--cadify-blaagraa);
  }
  .tekst {
    padding: 14px 16px 16px;
  }
  .navn {
    font-family: var(--cadify-font-heading);
    font-weight: 700;
    font-size: 16px;
    color: var(--cadify-navy);
    text-decoration: none;
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .navn::after {
    content: '';
    position: absolute;
    inset: 0;
  }
  .valg {
    position: absolute;
    top: 8px;
    right: 8px;
    display: flex;
    gap: 2px;
    background: var(--cadify-hvit);
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-knapp);
    opacity: 0;
    transition: opacity 0.15s;
    z-index: 1;
  }
  .kort:hover .valg,
  .kort:focus-within .valg {
    opacity: 1;
  }
  @media (hover: none) {
    .valg {
      opacity: 1;
    }
  }
  .tom {
    max-width: 520px;
    margin: 8vh auto 0;
    text-align: center;
    color: var(--cadify-blaagraa);
    padding: 40px 32px;
  }
  .tom h2 {
    margin: 12px 0 8px;
  }
  .tom p {
    color: var(--cadify-slate);
    margin: 0 0 20px;
  }
  .knapper {
    justify-content: flex-end;
    margin-top: 20px;
  }
  form p {
    margin: 8px 0 0;
  }
</style>
