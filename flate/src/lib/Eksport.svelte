<script lang="ts">
  // STEP-eksport av en revisjon. Tjeneren lager fila med solidcraft-cli og
  // leser den med OpenCascade før den merkes produksjonsklar.
  import { onMount, untrack } from 'svelte'
  import { api, feiltekst, type Eksport, visFeil } from './api'
  import { desimal, heltall, storrelse, tid } from './format'
  import { si } from './tilstand.svelte'
  import Ikon from './Ikon.svelte'

  let { id, hode, ulagret, endret }: { id: string; hode: string | null; ulagret: boolean; endret: number } = $props()

  let liste = $state<Eksport[] | null>(null)
  let feil = $state('')
  let arbeider = $state(false)

  async function hent() {
    try {
      liste = (await api<{ eksporter: Eksport[] }>(`/api/prosjekter/${id}/eksporter`)).eksporter
      feil = ''
    } catch (e) {
      feil = feiltekst(e)
    }
  }
  onMount(hent)
  $effect(() => {
    if (endret > 0) untrack(hent)
  })

  async function eksporter() {
    if (!hode || arbeider) return
    arbeider = true
    try {
      const svar = await api<{ eksport: Eksport }>(`/api/prosjekter/${id}/revisjoner/${hode}/step`, { json: {} })
      liste = [svar.eksport, ...(liste ?? [])]
      si(svar.eksport.produksjonsklar ? 'STEP-fila er kontrollert og produksjonsklar.' : 'STEP-fila er laget, men kontrollen fant avvik.', svar.eksport.produksjonsklar ? 'ok' : 'feil')
    } catch (e) {
      visFeil(e)
    } finally {
      arbeider = false
    }
  }
</script>

<div class="topp">
  <p>Eksporter den siste revisjonen som STEP (AP242). Fila leses med OpenCascade etterpå: formen må være gyldig, legemene lukket og volumet likt det som er modellert, før den merkes produksjonsklar.</p>
  {#if !hode}
    <div class="varsel">Lagre designet først. Eksporten gjelder en revisjon.</div>
  {:else}
    {#if ulagret}
      <div class="varsel">Du har ulagrede endringer. De er ikke med: eksporten gjelder revisjon <span class="mono">{hode.slice(0, 8)}</span>.</div>
    {:else}
      <div class="dempet liten-tekst">Siste revisjon er <span class="mono">{hode.slice(0, 8)}</span>.</div>
    {/if}
    <button class="cadify-btn cadify-btn-primary" disabled={arbeider} onclick={eksporter}>
      {#if arbeider}<span class="snurr"></span>Eksporterer og kontrollerer{:else}<Ikon navn="eksport" storrelse={16} />Eksporter STEP{/if}
    </button>
  {/if}
</div>

{#if feil}
  <div class="varsel feil inni">{feil}</div>
{:else if liste === null}
  <div class="inni"><span class="snurr"></span></div>
{:else if liste.length === 0}
  <p class="dempet inni">Ingen eksporter ennå.</p>
{:else}
  <ul>
    {#each liste as e (e.id)}
      {const o = $derived(e.kontroll.occt ?? {})}
      <li>
        <div class="rad linje">
          <span class="tilstand"><span class="cadify-prikk {e.produksjonsklar ? 'cadify-prikk-groenn' : 'cadify-prikk-roed'}"></span><strong>{e.produksjonsklar ? 'Produksjonsklar' : 'Ikke produksjonsklar'}</strong></span>
          <a class="cadify-btn cadify-btn-secondary liten" href="/api/prosjekter/{id}/eksporter/{e.id}/fil" download><Ikon navn="eksport" storrelse={14} />Last ned</a>
        </div>
        <div class="dempet liten-tekst">Revisjon <span class="mono">{e.revisjon.slice(0, 8)}</span> · {e.laget_av_navn} · {tid(e.tid)} · {storrelse(e.bytes)}</div>
        {#each e.kontroll.avvik ?? [] as a}
          <div class="varsel feil">{a}</div>
        {/each}
        {#if o.lest}
          <dl>
            <div><dt>Legemer</dt><dd>{heltall(o.solider)} <span class="dempet">av {heltall(e.kontroll.solidcraft?.legemer)}</span></dd></div>
            <div><dt>Flater</dt><dd>{heltall(o.flater)}</dd></div>
            <div><dt>Volum i fila</dt><dd>{heltall(o.volum_mm3)} mm³</dd></div>
            <div><dt>Avvik i volum</dt><dd>{e.kontroll.volumavvik_prosent == null ? '–' : `${desimal(e.kontroll.volumavvik_prosent)} %`}</dd></div>
          </dl>
        {/if}
        <div class="mono dempet sum" title="SHA-256 av fila: {e.sha256}">sha256 {e.sha256.slice(0, 16)}…</div>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .topp {
    padding: 14px 16px 16px;
    border-bottom: 1px solid var(--cadify-linje);
    background: var(--cadify-flate);
    display: grid;
    gap: 12px;
    justify-items: start;
  }
  .topp p {
    margin: 0;
    font-size: 13px;
  }
  .topp .varsel {
    background: var(--cadify-hvit);
    justify-self: stretch;
  }
  .inni {
    margin: 16px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    padding: 14px 16px;
    border-bottom: 1px solid var(--cadify-linje);
    display: grid;
    gap: 8px;
  }
  .linje {
    justify-content: space-between;
    flex-wrap: nowrap;
  }
  .tilstand strong {
    color: var(--cadify-navy);
    font-size: 14px;
  }
  dl {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px 16px;
    margin: 0;
  }
  dt {
    font-family: var(--cadify-font-heading);
    font-size: 10px;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--cadify-blaagraa);
  }
  dd {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--cadify-navy);
    font-variant-numeric: tabular-nums;
  }
  dd .dempet {
    font-weight: 400;
  }
  .sum {
    font-size: 11px;
  }
</style>
