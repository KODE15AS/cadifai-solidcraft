<script lang="ts">
  // To revisjoner ved siden av hverandre: bildene tegnes av tjeneren fra
  // samme kamera, endringene i parametere og tidslinje står i ord, og
  // linjediffen fra Git ligger under.
  import { api, feiltekst, type Diff, type Forslag, type Maal, type Revisjon } from './api'
  import { desimal, heltall, tid, yttermaal } from './format'
  import Dialog from './Dialog.svelte'
  import Ikon from './Ikon.svelte'

  let {
    id,
    revisjoner,
    fra: fraStart,
    til: tilStart,
    forslag,
    opptatt,
    godta,
    forkast,
    lukk,
  }: {
    id: string
    revisjoner: Revisjon[]
    fra: string
    til: string
    forslag?: Forslag
    opptatt: boolean
    godta: (f: Forslag) => void
    forkast: (f: Forslag) => void
    lukk: () => void
  } = $props()

  // svelte-ignore state_referenced_locally
  let fra = $state(fraStart)
  // svelte-ignore state_referenced_locally
  let til = $state(tilStart)
  let data = $state<Diff | null>(null)
  let feil = $state('')
  let visning = $state<'side' | 'glid'>('side')
  let glid = $state(50)

  const valg = $derived.by(() => {
    const liste = revisjoner.map((r) => ({ id: r.id, navn: `${r.kort} · ${r.melding} · ${tid(r.tid)}` }))
    for (const rev of [fraStart, tilStart]) {
      if (!liste.some((v) => v.id === rev)) liste.unshift({ id: rev, navn: `${rev.slice(0, 8)} · Forslag fra hugren` })
    }
    return liste
  })
  const navn = (rev: string) => {
    const r = revisjoner.find((x) => x.id === rev)
    return r ? `${r.kort} · ${r.melding}` : `${rev.slice(0, 8)} · Forslag fra hugren`
  }
  /** Knappene for å avgjøre gjelder bare når dialogen viser forslaget slik det ble åpnet. */
  const avgjor = $derived(forslag && forslag.status === 'klart' && fra === fraStart && til === tilStart ? forslag : null)

  $effect(() => {
    const [a, b] = [fra, til]
    data = null
    feil = ''
    if (a === b) return
    let gjelder = true
    api<Diff>(`/api/prosjekter/${id}/diff?fra=${a}&til=${b}`)
      .then((d) => gjelder && (data = d))
      .catch((e) => gjelder && (feil = feiltekst(e)))
    return () => {
      gjelder = false
    }
  })

  const bilde = (rev: string, mot: string) => `/api/prosjekter/${id}/bilde/${rev}?mot=${mot}&b=1024`
  const slag = { parameter: 'Parameter', steg: 'Steg', annet: 'Annet' }
  const hva = { lagt_til: 'Lagt til', fjernet: 'Fjernet', endret: 'Endret' }

  function endring(a: number | undefined, b: number | undefined, enhet: string): string {
    if (a == null || b == null) return ''
    const d = b - a
    if (Math.abs(d) < 1e-9) return 'uendret'
    const prosent = a !== 0 ? ` (${d > 0 ? '+' : '−'}${desimal(Math.abs((d / a) * 100))} %)` : ''
    return `${d > 0 ? '+' : '−'}${desimal(Math.abs(d))} ${enhet}${prosent}`
  }
  const linjer = $derived(
    (data?.tekstdiff ?? '')
      .split('\n')
      .filter((l) => !/^(diff --git|index |--- |\+\+\+ )/.test(l))
      .map((l) => ({ tekst: l, slag: l.startsWith('@@') ? 'sted' : l.startsWith('+') ? 'ny' : l.startsWith('-') ? 'gammel' : '' })),
  )
</script>

{#snippet tall(m: Maal)}
  {#if m.feil_maaling}
    <span class="dempet">Kunne ikke måles: {m.feil_maaling}</span>
  {:else}
    <dl>
      <div><dt>Yttermål</dt><dd>{yttermaal(m.grenser?.storrelse)}</dd></div>
      <div><dt>Volum</dt><dd>{heltall(m.volum_mm3)} mm³</dd></div>
      <div><dt>Legemer</dt><dd>{heltall(m.legemer)}</dd></div>
    </dl>
    {#each m.feil ?? [] as f}
      <div class="varsel feil">Steget {f.steg} feiler: {f.feil}</div>
    {/each}
  {/if}
{/snippet}

<Dialog tittel={forslag ? `Forslag fra hugren${forslag.tittel ? `: ${forslag.tittel}` : ''}` : 'Sammenlign revisjoner'} bred {lukk}>
  <div class="velg">
    <label>
      <span class="ledetekst">Fra</span>
      <select class="felt" bind:value={fra}>
        {#each valg as v (v.id)}<option value={v.id}>{v.navn}</option>{/each}
      </select>
    </label>
    <button class="ikonknapp bytt" title="Bytt om" aria-label="Bytt om fra og til" onclick={() => ([fra, til] = [til, fra])}><Ikon navn="diff" /></button>
    <label>
      <span class="ledetekst">Til</span>
      <select class="felt" bind:value={til}>
        {#each valg as v (v.id)}<option value={v.id}>{v.navn}</option>{/each}
      </select>
    </label>
    <div class="modus" role="group" aria-label="Visning av bildene">
      <button aria-pressed={visning === 'side'} onclick={() => (visning = 'side')}>Side om side</button>
      <button aria-pressed={visning === 'glid'} onclick={() => (visning = 'glid')}>Oppå hverandre</button>
    </div>
  </div>

  {#if fra === til}
    <p class="varsel">Velg to forskjellige revisjoner.</p>
  {:else}
    {#if visning === 'side'}
      <div class="bilder">
        <figure>
          <figcaption><span class="merke">Fra</span> {navn(fra)}</figcaption>
          <img src={bilde(fra, til)} alt="Modellen i revisjonen det sammenlignes fra" />
          {#if data}{@render tall(data.maal.fra)}{/if}
        </figure>
        <figure>
          <figcaption><span class="merke">Til</span> {navn(til)}</figcaption>
          <img src={bilde(til, fra)} alt="Modellen i revisjonen det sammenlignes til" />
          {#if data}{@render tall(data.maal.til)}{/if}
        </figure>
      </div>
    {:else}
      <div class="glid">
        <div class="lag">
          <img src={bilde(til, fra)} alt="Modellen i revisjonen det sammenlignes til" />
          <img class="over" src={bilde(fra, til)} alt="Modellen i revisjonen det sammenlignes fra" style:clip-path="inset(0 {100 - glid}% 0 0)" />
          <div class="strek" style:left="{glid}%"></div>
          <span class="merke v">Fra</span>
          <span class="merke h">Til</span>
        </div>
        <input type="range" min="0" max="100" bind:value={glid} aria-label="Hvor mye av bildet som viser revisjonen det sammenlignes fra" />
      </div>
    {/if}
    <p class="dempet liten-tekst kamera">Begge bildene er tegnet av tjeneren fra samme kamera, så forskjellen i form og størrelse er reell.</p>

    {#if feil}
      <div class="varsel feil">{feil}</div>
    {:else if !data}
      <div class="rad"><span class="snurr"></span>Sammenligner</div>
    {:else}
      <div class="to">
        <section>
          <h3>Endringer i designet</h3>
          {#if data.endringer.length === 0}
            <p class="dempet">Ingen forskjell i parametere eller steg i tidslinjen.</p>
          {:else}
            <table class="tabell">
              <thead><tr><th>Hva</th><th>Navn</th><th>Fra</th><th>Til</th></tr></thead>
              <tbody>
                {#each data.endringer as e}
                  <tr>
                    <td><span class="merke">{slag[e.slag]}</span> {hva[e.hva].toLowerCase()}</td>
                    <td><strong>{e.navn}</strong>{#if e.felt}<span class="dempet"> · {e.felt}</span>{/if}</td>
                    <td class="mono verdi">{e.fra ?? ''}</td>
                    <td class="mono verdi">{e.til ?? ''}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          {/if}
        </section>
        <section>
          <h3>Mål</h3>
          {#if data.maal.fra.feil_maaling || data.maal.til.feil_maaling}
            <p class="dempet">Målene kunne ikke regnes ut for begge revisjonene.</p>
          {:else}
            <table class="tabell">
              <thead><tr><th></th><th class="tall">Fra</th><th class="tall">Til</th><th class="tall">Forskjell</th></tr></thead>
              <tbody>
                <tr><td>Volum</td><td class="tall">{heltall(data.maal.fra.volum_mm3)} mm³</td><td class="tall">{heltall(data.maal.til.volum_mm3)} mm³</td><td class="tall">{endring(data.maal.fra.volum_mm3, data.maal.til.volum_mm3, 'mm³')}</td></tr>
                <tr><td>Overflate</td><td class="tall">{heltall(data.maal.fra.areal_mm2)} mm²</td><td class="tall">{heltall(data.maal.til.areal_mm2)} mm²</td><td class="tall">{endring(data.maal.fra.areal_mm2, data.maal.til.areal_mm2, 'mm²')}</td></tr>
                {#each ['Lengde X', 'Bredde Y', 'Høyde Z'] as akse, i}
                  <tr><td>{akse}</td><td class="tall">{desimal(data.maal.fra.grenser?.storrelse[i])} mm</td><td class="tall">{desimal(data.maal.til.grenser?.storrelse[i])} mm</td><td class="tall">{endring(data.maal.fra.grenser?.storrelse[i], data.maal.til.grenser?.storrelse[i], 'mm')}</td></tr>
                {/each}
                <tr><td>Legemer</td><td class="tall">{heltall(data.maal.fra.legemer)}</td><td class="tall">{heltall(data.maal.til.legemer)}</td><td class="tall">{endring(data.maal.fra.legemer, data.maal.til.legemer, '')}</td></tr>
              </tbody>
            </table>
          {/if}
        </section>
      </div>

      <details>
        <summary>Tekstdiff av designfila ({linjer.filter((l) => l.slag === 'ny').length} linjer inn, {linjer.filter((l) => l.slag === 'gammel').length} ut)</summary>
        {#if linjer.length <= 1}
          <p class="dempet">Fila er lik i de to revisjonene.</p>
        {:else}
          <pre class="mono">{#each linjer as l}<span class={l.slag}>{l.tekst}{'\n'}</span>{/each}</pre>
        {/if}
      </details>
    {/if}
  {/if}

  {#if avgjor}
    <div class="avgjor">
      <span>Godtar du, flettes forslaget inn og blir den nyeste revisjonen. Forkaster du, slettes grenen.</span>
      <span class="rad">
        <button class="cadify-btn cadify-btn-secondary" disabled={opptatt} onclick={() => forkast(avgjor)}>Forkast</button>
        <button class="cadify-btn cadify-btn-primary" disabled={opptatt} onclick={() => godta(avgjor)}>Godta forslaget</button>
      </span>
    </div>
  {/if}
</Dialog>

<style>
  .velg {
    display: flex;
    align-items: flex-end;
    gap: 10px;
    flex-wrap: wrap;
    margin-bottom: 16px;
  }
  .velg label {
    flex: 1 1 240px;
    min-width: 0;
  }
  .bytt {
    transform: rotate(90deg);
    margin-bottom: 3px;
  }
  .modus {
    display: flex;
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-knapp);
    overflow: hidden;
    margin-bottom: 1px;
  }
  .modus button {
    border: none;
    background: var(--cadify-hvit);
    padding: 10px 14px;
    font-size: 13px;
    cursor: pointer;
    color: var(--cadify-slate);
  }
  .modus button[aria-pressed='true'] {
    background: var(--cadify-navy);
    color: var(--cadify-hvit);
  }
  .bilder {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
  }
  figure {
    margin: 0;
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-kort);
    overflow: hidden;
    min-width: 0;
  }
  figcaption {
    padding: 8px 12px;
    font-size: 13px;
    border-bottom: 1px solid var(--cadify-linje);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  figure img,
  .lag img {
    display: block;
    width: 100%;
    aspect-ratio: 4 / 3;
    object-fit: contain;
    background: var(--cadify-flate);
  }
  dl {
    display: flex;
    gap: 24px;
    flex-wrap: wrap;
    margin: 0;
    padding: 10px 12px;
    border-top: 1px solid var(--cadify-linje);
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
  figure .varsel {
    margin: 0 12px 12px;
  }
  .glid {
    max-width: 860px;
    margin: 0 auto;
  }
  .lag {
    position: relative;
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-kort);
    overflow: hidden;
  }
  .lag .over {
    position: absolute;
    inset: 0;
    height: 100%;
  }
  .strek {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    margin-left: -1px;
    background: var(--cadify-oransje);
  }
  .lag .merke {
    position: absolute;
    top: 10px;
  }
  .lag .v {
    left: 10px;
  }
  .lag .h {
    right: 10px;
  }
  .glid input {
    width: 100%;
    margin-top: 8px;
    accent-color: var(--cadify-oransje);
  }
  .kamera {
    margin: 8px 0 20px;
  }
  .to {
    display: grid;
    grid-template-columns: 1.2fr 1fr;
    gap: 28px;
    align-items: start;
  }
  h3 {
    font-size: 13px;
    text-transform: uppercase;
    letter-spacing: 0.5px;
    margin: 0 0 8px;
  }
  .verdi {
    overflow-wrap: anywhere;
  }
  details {
    margin-top: 24px;
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-kort);
  }
  summary {
    padding: 10px 14px;
    cursor: pointer;
    font-weight: 600;
    font-size: 13px;
  }
  details p {
    margin: 0;
    padding: 0 14px 12px;
  }
  pre {
    margin: 0;
    padding: 10px 0;
    border-top: 1px solid var(--cadify-linje);
    overflow: auto;
    max-height: 420px;
    line-height: 1.5;
  }
  pre span {
    display: block;
    padding: 0 14px;
    white-space: pre;
  }
  pre .ny {
    background: color-mix(in srgb, var(--cadify-groenn) 14%, transparent);
  }
  pre .gammel {
    background: color-mix(in srgb, var(--cadify-roed) 12%, transparent);
  }
  pre .sted {
    color: var(--cadify-blaagraa);
    background: var(--cadify-flate);
  }
  .avgjor {
    position: sticky;
    bottom: -24px;
    margin: 24px -24px -24px;
    padding: 14px 24px;
    background: var(--cadify-hvit);
    border-top: 1px solid var(--cadify-linje);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
    font-size: 13px;
  }
  @media (max-width: 800px) {
    .bilder,
    .to {
      grid-template-columns: 1fr;
    }
  }
</style>
