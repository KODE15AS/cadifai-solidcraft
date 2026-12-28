<script lang="ts">
  // Revisjonene på hovedgrenen: hver lagring, hver tilbakestilling og
  // hvert godtatt forslag er en commit i Git-repoet til prosjektet.
  import type { Revisjon } from './api'
  import { tid } from './format'
  import Ikon from './Ikon.svelte'

  let {
    id,
    revisjoner,
    hode,
    vist,
    klar,
    aapne,
    diff,
    tilbakestill,
  }: {
    id: string
    revisjoner: Revisjon[]
    hode: string | null
    vist: string | null
    klar: boolean
    aapne: (rev: Revisjon) => void
    diff: (fra: string, til: string) => void
    tilbakestill: (rev: Revisjon) => void
  } = $props()
</script>

{#if revisjoner.length === 0}
  <div class="tom">
    <Ikon navn="historikk" storrelse={36} />
    <p><strong>Ingen revisjoner ennå</strong></p>
    <p>Lag noe i editoren og trykk Lagre (Ctrl+S). Hver lagring blir en revisjon du kan åpne, sammenligne med og gå tilbake til.</p>
  </div>
{:else}
  {#if revisjoner.length > 1}
    <div class="verktoy">
      <button class="cadify-btn cadify-btn-secondary liten" onclick={() => diff(revisjoner[revisjoner.length - 1].id, revisjoner[0].id)}><Ikon navn="diff" storrelse={14} />Sammenlign to revisjoner</button>
    </div>
  {/if}
  <ol>
    {#each revisjoner as rev (rev.id)}
      <li class={{ vises: rev.id === vist }}>
        <button class="bilde" onclick={() => aapne(rev)} disabled={!klar} title="Åpne revisjonen i editoren">
          <img src="/api/prosjekter/{id}/bilde/{rev.id}?b=320" alt="" loading="lazy" />
        </button>
        <div class="tekst">
          <div class="melding" title={rev.detaljer || rev.melding}>{rev.melding}</div>
          <div class="dempet liten-tekst">{rev.forfatter} · {tid(rev.tid)}</div>
          <div class="merker">
            <span class="mono dempet">{rev.kort}</span>
            {#if rev.id === hode}<span class="merke">Siste</span>{/if}
            {#if rev.id === vist && rev.id !== hode}<span class="merke">Vises</span>{/if}
            {#if rev.fletting}<span class="merke">Godtatt forslag</span>{/if}
          </div>
          <div class="valg">
            <button class="lenkeknapp" disabled={!klar || rev.id === vist} onclick={() => aapne(rev)}>Åpne</button>
            {#if rev.foreldre.length}
              <button class="lenkeknapp" onclick={() => diff(rev.foreldre[0], rev.id)}>Endringer</button>
            {/if}
            {#if rev.id !== hode}
              <button class="lenkeknapp" onclick={() => diff(rev.id, hode!)}>Mot siste</button>
              <button class="lenkeknapp" disabled={!klar} onclick={() => tilbakestill(rev)}>Tilbakestill</button>
            {/if}
          </div>
        </div>
      </li>
    {/each}
  </ol>
{/if}

<style>
  .tom {
    padding: 40px 28px;
    text-align: center;
    color: var(--cadify-blaagraa);
  }
  .tom p {
    margin: 8px 0 0;
    color: var(--cadify-slate);
    font-size: 14px;
  }
  .verktoy {
    padding: 12px 16px;
    border-bottom: 1px solid var(--cadify-linje);
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    display: flex;
    gap: 12px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--cadify-linje);
    border-left: 3px solid transparent;
  }
  li.vises {
    background: var(--cadify-flate);
    border-left-color: var(--cadify-oransje);
  }
  .bilde {
    flex: none;
    width: 88px;
    height: 66px;
    padding: 0;
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-kort);
    background: var(--cadify-flate);
    overflow: hidden;
    cursor: pointer;
  }
  .bilde:disabled {
    cursor: default;
  }
  .bilde:not(:disabled):hover {
    border-color: var(--cadify-oransje);
  }
  .bilde img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .tekst {
    min-width: 0;
    flex: 1;
  }
  .melding {
    font-weight: 600;
    color: var(--cadify-navy);
    font-size: 14px;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }
  .merker {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    margin-top: 2px;
  }
  .valg {
    display: flex;
    gap: 14px;
    flex-wrap: wrap;
    margin-top: 6px;
  }
</style>
