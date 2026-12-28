<script lang="ts">
  import { onMount } from 'svelte'
  import { api, feiltekst, hentMeg, visFeil } from './lib/api'
  import { lukk, meldinger, okt, si, vakt } from './lib/tilstand.svelte'
  import Arbeidsflate from './lib/Arbeidsflate.svelte'
  import Dialog from './lib/Dialog.svelte'
  import Forbruk from './lib/Forbruk.svelte'
  import Ikon from './lib/Ikon.svelte'
  import Om from './lib/Om.svelte'
  import Prosjektliste from './lib/Prosjektliste.svelte'

  type Rute = { side: 'liste' } | { side: 'forbruk' } | { side: 'prosjekt'; id: string }

  function les(): Rute {
    const [a, b] = location.hash.replace(/^#\/?/, '').split('/')
    if (a === 'p' && /^[0-9a-f-]{36}$/.test(b ?? '')) return { side: 'prosjekt', id: b }
    if (a === 'forbruk') return { side: 'forbruk' }
    return { side: 'liste' }
  }
  const sti = (r: Rute) => (r.side === 'prosjekt' ? `#/p/${r.id}` : r.side === 'forbruk' ? '#/forbruk' : '#/')

  let rute = $state<Rute>(les())
  let startfeil = $state('')
  let meny = $state(false)
  let om = $state(false)

  // Fram og tilbake i nettleseren. Har prosjektet ulagrede endringer,
  // spør arbeidsflaten først, og sier personen nei, settes adressen tilbake.
  async function byttet() {
    const ny = les()
    if (sti(ny) === sti(rute)) return
    if (vakt.spor && !(await vakt.spor())) {
      history.replaceState(null, '', sti(rute))
      return
    }
    rute = ny
  }

  onMount(() => {
    hentMeg().catch((e) => (startfeil = feiltekst(e)))
    addEventListener('hashchange', byttet)
    // Rammen med editoren sier fra når den har mistet økten.
    const hor = (e: MessageEvent) => {
      if (e.origin === location.origin && e.data?.cadifaiOkt === false) okt.utlopt = true
    }
    addEventListener('message', hor)
    return () => {
      removeEventListener('hashchange', byttet)
      removeEventListener('message', hor)
    }
  })

  // Økten er ute: personen logger inn i en egen fane, og denne siden
  // merker selv at økten er tilbake. Designet i editoren står urørt.
  $effect(() => {
    if (!okt.utlopt) return
    const klokke = setInterval(async () => {
      const svar = await fetch('/api/meg', { credentials: 'same-origin' }).catch(() => null)
      if (svar?.ok) {
        await hentMeg().catch(() => {})
        si('Du er logget inn igjen.')
      }
    }, 2000)
    return () => clearInterval(klokke)
  })

  async function velgFirma(id: number) {
    meny = false
    if (id === okt.meg?.firma?.id) return
    try {
      await api('/api/firma', { json: { id } })
      await hentMeg()
      location.hash = '#/'
      rute = { side: 'liste' }
    } catch (e) {
      visFeil(e)
    }
  }
</script>

{#if !okt.meg}
  <div class="midt">
    {#if startfeil}
      <div class="cadify-card">
        <h2>Cadifai 3D-CAD</h2>
        <p>{startfeil}</p>
        <button class="cadify-btn cadify-btn-primary" onclick={() => location.reload()}>Prøv igjen</button>
      </div>
    {:else}
      <span class="snurr"></span>
    {/if}
  </div>
{:else if rute.side === 'prosjekt'}
  {#key rute.id + ':' + okt.meg.firma?.id}
    <Arbeidsflate id={rute.id} om={() => (om = true)} />
  {/key}
{:else}
  <div class="side">
    <header class="cadify-header">
      <a href="#/" class="merkevare" aria-label="Cadifai 3D-CAD, prosjektene">
        <img class="cadify-logo" src="/flate/cadify-logo.png" alt="Cadify" />
        <span class="produkt">3D-CAD</span>
      </a>
      <nav>
        <a href="#/" class={{ aktiv: rute.side === 'liste' }}>Prosjekter</a>
        <a href="#/forbruk" class={{ aktiv: rute.side === 'forbruk' }}>Forbruk</a>
      </nav>
      <div class="bruker">
        <button class="brukerknapp" onclick={() => (meny = !meny)} aria-expanded={meny} aria-haspopup="menu">
          <Ikon navn="bruker" />
          <span class="hvem">
            <strong>{okt.meg.person.navn}</strong>
            <small>{okt.meg.firma?.navn ?? 'Uten firma'}</small>
          </span>
        </button>
        {#if meny}
          <button class="menyslor" aria-label="Lukk menyen" onclick={() => (meny = false)}></button>
          <div class="meny" role="menu">
            {#if okt.meg.firmaer.length > 1}
              <div class="menytittel">Arbeider for</div>
              {#each okt.meg.firmaer as f (f.id)}
                <button role="menuitemradio" aria-checked={f.id === okt.meg.firma?.id} onclick={() => velgFirma(f.id)}>
                  <span class="valgt">{#if f.id === okt.meg.firma?.id}<Ikon navn="hake" storrelse={16} />{/if}</span>
                  {f.navn}
                </button>
              {/each}
              <hr />
            {/if}
            <button role="menuitem" onclick={() => ((om = true), (meny = false))}><span class="valgt"><Ikon navn="info" storrelse={16} /></span>Om Cadifai 3D-CAD</button>
            <a role="menuitem" href="/oidc/logg-ut"><span class="valgt"></span>Logg ut</a>
          </div>
        {/if}
      </div>
    </header>
    <main>
      {#if !okt.meg.firma}
        <div class="varsel feil">Du er ikke knyttet til noe firma i Kontakter. Prosjektene tilhører et firma. Be administratoren i firmaet ditt om å legge deg til.</div>
      {:else if rute.side === 'forbruk'}
        {#key okt.meg.firma.id}<Forbruk />{/key}
      {:else}
        {#key okt.meg.firma.id}<Prosjektliste />{/key}
      {/if}
    </main>
  </div>
{/if}

{#if om}
  <Om lukk={() => (om = false)} />
{/if}

{#if okt.utlopt}
  <Dialog tittel="Økten er utløpt">
    <p>Du må logge inn på nytt. Det du har åpent i denne fanen, står urørt: logg inn i en ny fane, så fortsetter du her.</p>
    <a class="cadify-btn cadify-btn-primary" href="/oidc/logg-inn?til=/oidc/ferdig" target="_blank" rel="opener">Logg inn i ny fane</a>
  </Dialog>
{/if}

<div class="meldinger" aria-live="polite">
  {#each meldinger as m (m.id)}
    <div class="melding {m.slag}" role={m.slag === 'feil' ? 'alert' : 'status'}>
      <span class="cadify-prikk {m.slag === 'feil' ? 'cadify-prikk-roed' : m.slag === 'ok' ? 'cadify-prikk-groenn' : ''}"></span>
      <span>{m.tekst}</span>
      <button class="ikonknapp" onclick={() => lukk(m.id)} aria-label="Lukk meldingen"><Ikon navn="kryss" storrelse={14} /></button>
    </div>
  {/each}
</div>

<style>
  .midt {
    height: 100%;
    display: grid;
    place-items: center;
    background: var(--cadify-flate);
  }
  .side {
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--cadify-flate);
  }
  header {
    gap: 28px;
    flex: none;
  }
  .merkevare {
    display: flex;
    align-items: center;
    gap: 14px;
    text-decoration: none;
  }
  .produkt {
    font-family: var(--cadify-font-heading);
    font-weight: 700;
    font-size: 17px;
    color: var(--cadify-navy);
    padding-left: 14px;
    border-left: 1px solid var(--cadify-linje);
    white-space: nowrap;
  }
  nav {
    display: flex;
    gap: 4px;
    flex: 1;
  }
  nav a {
    font-family: var(--cadify-font-heading);
    font-size: 13px;
    font-weight: 700;
    letter-spacing: 0.4px;
    text-transform: uppercase;
    text-decoration: none;
    color: var(--cadify-blaagraa);
    padding: 8px 12px;
    border-bottom: 2px solid transparent;
  }
  nav a:hover {
    color: var(--cadify-navy);
  }
  nav a.aktiv {
    color: var(--cadify-navy);
    border-bottom-color: var(--cadify-oransje);
  }
  .bruker {
    position: relative;
  }
  .brukerknapp {
    display: flex;
    align-items: center;
    gap: 10px;
    border: 1px solid transparent;
    background: none;
    padding: 6px 10px;
    border-radius: var(--cadify-radius-knapp);
    cursor: pointer;
    color: var(--cadify-slate);
  }
  .brukerknapp:hover,
  .brukerknapp[aria-expanded='true'] {
    border-color: var(--cadify-linje);
    background: var(--cadify-flate);
  }
  .hvem {
    display: grid;
    text-align: left;
    line-height: 1.25;
  }
  .hvem strong {
    font-size: 13px;
    color: var(--cadify-navy);
  }
  .hvem small {
    font-size: 12px;
    color: var(--cadify-blaagraa);
  }
  .menyslor {
    position: fixed;
    inset: 0;
    z-index: 20;
    border: none;
    background: none;
    cursor: default;
  }
  .meny {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    z-index: 21;
    min-width: 240px;
    background: var(--cadify-hvit);
    border: 1px solid var(--cadify-linje);
    border-radius: var(--cadify-radius-kort);
    box-shadow: 0 10px 30px color-mix(in srgb, var(--cadify-slate) 18%, transparent);
    padding: 6px;
  }
  .meny button,
  .meny a {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 8px 10px;
    border: none;
    background: none;
    text-align: left;
    font-size: 14px;
    color: var(--cadify-slate);
    text-decoration: none;
    border-radius: var(--cadify-radius-knapp);
    cursor: pointer;
  }
  .meny button:hover,
  .meny a:hover {
    background: var(--cadify-flate);
    color: var(--cadify-navy);
  }
  .valgt {
    width: 16px;
    height: 16px;
    display: inline-grid;
    color: var(--cadify-oransje);
  }
  .menytittel {
    font-family: var(--cadify-font-heading);
    font-size: 11px;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--cadify-blaagraa);
    padding: 6px 10px 2px;
  }
  .meny hr {
    border: none;
    border-top: 1px solid var(--cadify-linje);
    margin: 6px 0;
  }
  main {
    flex: 1;
    overflow: auto;
    padding: 32px clamp(16px, 4vw, 48px) 48px;
  }
  .meldinger {
    position: fixed;
    left: 20px;
    bottom: 20px;
    z-index: 80;
    display: grid;
    gap: 8px;
    width: min(440px, calc(100vw - 40px));
    pointer-events: none;
  }
  .melding {
    pointer-events: auto;
    display: flex;
    align-items: center;
    gap: 10px;
    background: var(--cadify-navy);
    color: var(--cadify-hvit);
    padding: 8px 8px 8px 16px;
    border-radius: var(--cadify-radius-kort);
    font-size: 14px;
    box-shadow: 0 10px 30px color-mix(in srgb, var(--cadify-navy) 30%, transparent);
  }
  .melding span:nth-child(2) {
    flex: 1;
  }
  .melding .ikonknapp {
    color: var(--cadify-hvit);
  }
  .melding .ikonknapp:hover {
    background: color-mix(in srgb, var(--cadify-hvit) 15%, transparent);
    color: var(--cadify-hvit);
  }
  @media (max-width: 640px) {
    .cadify-logo {
      display: none;
    }
    .produkt {
      border: none;
      padding: 0;
    }
    .hvem {
      display: none;
    }
  }
</style>
