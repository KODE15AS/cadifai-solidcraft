<script lang="ts">
  // Forbruket til firmaet hos hugren: hvert kall til modellen loggføres
  // med firma, prosjekt, tokens og kostnad.
  import { onMount } from 'svelte'
  import { api, feiltekst } from './api'
  import { heltall, tid, usd } from './format'
  import { okt } from './tilstand.svelte'

  interface Maaned {
    maaned: string
    kall: number
    inn_tokens: number
    ut_tokens: number
    kostnad_usd: number | null
  }
  interface Jobb {
    forslag_id: string | null
    prosjekt: string | null
    oppdrag: string | null
    person_navn: string
    modell: string
    tid: string
    kall: number
    inn_tokens: number
    ut_tokens: number
    kostnad_usd: number | null
  }
  interface Svar {
    maaneder: Maaned[]
    jobber: Jobb[]
    tokens_brukt: number
    tokens_tak: number
    modell: string
  }

  let data = $state<Svar | null>(null)
  let feil = $state('')

  onMount(async () => {
    try {
      data = await api<Svar>('/api/forbruk')
    } catch (e) {
      feil = feiltekst(e)
    }
  })

  const andel = $derived(data && data.tokens_tak > 0 ? Math.min(100, (data.tokens_brukt / data.tokens_tak) * 100) : 0)
  const navn = (m: string) => {
    const [aar, mnd] = m.split('-').map(Number)
    return new Intl.DateTimeFormat('nb-NO', { month: 'long', year: 'numeric' }).format(new Date(aar, mnd - 1, 1))
  }
</script>

<div class="cadify-kicker">{okt.meg?.firma?.navn}</div>
<h1>Forbruk</h1>
<p class="ingress">Hugren bruker en språkmodell når den arbeider. Hvert kall loggføres med firma, prosjekt, tokens og kostnad. Modellering, lagring, revisjoner og eksport i editoren bruker ingen tokens.</p>

{#if feil}
  <div class="varsel feil">{feil}</div>
{:else if !data}
  <span class="snurr"></span>
{:else}
  <section class="cadify-card ramme">
    <div class="nokkeltall">
      <div>
        <div class="ledetekst">Brukt denne måneden</div>
        <div class="stort">{heltall(data.tokens_brukt)} <span>av {heltall(data.tokens_tak)} tokens</span></div>
      </div>
      <div>
        <div class="ledetekst">Modell</div>
        <div class="mono">{data.modell}</div>
      </div>
    </div>
    <div class="maaler" role="progressbar" aria-label="Andel av månedens ramme som er brukt" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(andel)}><div style:width="{andel}%"></div></div>
    <p class="dempet liten-tekst">Når rammen er brukt opp, tar ikke hugren nye jobber før neste måned. Alt annet virker som før.</p>
  </section>

  <section class="cadify-card">
    <h2>Per måned</h2>
    {#if data.maaneder.length === 0}
      <p class="dempet">Hugren er ikke brukt ennå.</p>
    {:else}
      <div class="rull">
        <table class="tabell">
          <thead><tr><th>Måned</th><th class="tall">Kall</th><th class="tall">Tokens inn</th><th class="tall">Tokens ut</th><th class="tall">Kostnad</th></tr></thead>
          <tbody>
            {#each data.maaneder as m (m.maaned)}
              <tr><td>{navn(m.maaned)}</td><td class="tall">{heltall(m.kall)}</td><td class="tall">{heltall(m.inn_tokens)}</td><td class="tall">{heltall(m.ut_tokens)}</td><td class="tall">{usd(m.kostnad_usd)}</td></tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>

  <section class="cadify-card">
    <h2>Siste jobber</h2>
    {#if data.jobber.length === 0}
      <p class="dempet">Ingen jobber ennå.</p>
    {:else}
      <div class="rull">
        <table class="tabell">
          <thead><tr><th>Når</th><th>Prosjekt</th><th>Oppdrag</th><th>Bestilt av</th><th class="tall">Kall</th><th class="tall">Tokens</th><th class="tall">Kostnad</th></tr></thead>
          <tbody>
            {#each data.jobber as j}
              <tr>
                <td class="smal">{tid(j.tid)}</td>
                <td>{j.prosjekt ?? '–'}</td>
                <td class="oppdrag" title={j.oppdrag ?? ''}>{j.oppdrag ?? '–'}</td>
                <td>{j.person_navn}</td>
                <td class="tall">{heltall(j.kall)}</td>
                <td class="tall">{heltall(j.inn_tokens + j.ut_tokens)}</td>
                <td class="tall">{usd(j.kostnad_usd)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>
{/if}

<style>
  h1 {
    margin: 2px 0 8px;
    font-size: 28px;
  }
  .ingress {
    max-width: 720px;
    margin: 0 0 24px;
  }
  section {
    margin-bottom: 20px;
    max-width: 1100px;
  }
  h2 {
    margin: 0 0 12px;
    font-size: 16px;
  }
  .nokkeltall {
    display: flex;
    gap: 48px;
    flex-wrap: wrap;
    align-items: flex-end;
  }
  .stort {
    font-family: var(--cadify-font-heading);
    font-weight: 700;
    font-size: 28px;
    color: var(--cadify-navy);
    font-variant-numeric: tabular-nums;
  }
  .stort span {
    font-family: var(--cadify-font-body);
    font-weight: 400;
    font-size: 15px;
    color: var(--cadify-blaagraa);
  }
  .maaler {
    height: 8px;
    background: var(--cadify-flate);
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-kort);
    overflow: hidden;
    margin: 16px 0 8px;
  }
  .maaler div {
    height: 100%;
    background: var(--cadify-gradient);
  }
  .ramme p {
    margin: 0;
  }
  .rull {
    overflow-x: auto;
  }
  .smal {
    white-space: nowrap;
  }
  .oppdrag {
    max-width: 360px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
