<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikon from './Ikon.svelte'

  let { tittel, bred = false, lukk, children }: { tittel: string; bred?: boolean; lukk?: () => void; children: Snippet } = $props()

  function tast(e: KeyboardEvent) {
    if (e.key === 'Escape' && lukk) lukk()
  }
</script>

<svelte:window onkeydown={tast} />

<div class="slor" role="presentation" onclick={(e) => e.target === e.currentTarget && lukk?.()}>
  <div class={['dialog', bred && 'bred']} role="dialog" aria-modal="true" aria-label={tittel}>
    <header>
      <h2>{tittel}</h2>
      {#if lukk}
        <button class="ikonknapp" onclick={lukk} aria-label="Lukk"><Ikon navn="kryss" /></button>
      {/if}
    </header>
    <div class="innhold">
      {@render children()}
    </div>
  </div>
</div>

<style>
  .slor {
    position: fixed;
    inset: 0;
    z-index: 50;
    background: color-mix(in srgb, var(--cadify-navy) 55%, transparent);
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .dialog {
    background: var(--cadify-hvit);
    border-radius: var(--cadify-radius-kort);
    width: min(520px, 100%);
    max-height: calc(100vh - 48px);
    display: flex;
    flex-direction: column;
    box-shadow: 0 20px 60px color-mix(in srgb, var(--cadify-navy) 35%, transparent);
  }
  .dialog.bred {
    width: min(1280px, 100%);
    height: calc(100vh - 48px);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 16px 24px;
    border-bottom: 1px solid var(--cadify-linje);
  }
  h2 {
    margin: 0;
    font-size: 18px;
  }
  .innhold {
    padding: 20px 24px 24px;
    overflow: auto;
    flex: 1;
  }
</style>
