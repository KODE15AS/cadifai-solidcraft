<script lang="ts">
  // Hva tjenesten er bygget av, og lisensene. Tjenesten heter Cadifai:
  // navnet og logoen til SolidCraft er beskyttet (LICENSE-BRAND) og brukes
  // bare til å si hvilken motor som kjører.
  import { okt } from './tilstand.svelte'
  import Dialog from './Dialog.svelte'

  let { lukk }: { lukk: () => void } = $props()
  const sc = $derived(okt.meg!.solidcraft)
</script>

<Dialog tittel="Om Cadifai 3D-CAD" {lukk}>
  <p>Cadifai 3D-CAD er parametrisk 3D-modellering i nettleseren, med revisjoner i Git og en assisterende hugr. Tjenesten leveres av Cadify.</p>

  <h3>3D-motoren</h3>
  <p>
    Modelleringen gjøres av <a href="https://solidcraft.io" target="_blank" rel="noopener">SolidCraft</a> {sc.versjon}, som er åpen kildekode under MIT- eller Apache 2.0-lisensen. Motoren kjører uendret: i nettleseren din som WebAssembly, og på tjeneren for bilder og eksport. Cadifai er ikke
    tilknyttet eller godkjent av SolidCraft-prosjektet.
  </p>
  <ul>
    <li><a href="{sc.sti}NOTICE" target="_blank">Opphavsrett og merknader (NOTICE)</a></li>
    <li><a href="{sc.sti}LICENSE-MIT" target="_blank">MIT-lisensen</a> · <a href="{sc.sti}LICENSE-APACHE" target="_blank">Apache 2.0-lisensen</a></li>
    <li><a href="{sc.sti}THIRD-PARTY-LICENSES.txt" target="_blank">Lisensene til tredjepartskoden i motoren</a></li>
    <li><a href="https://github.com/tangency-labs/solidcraft/blob/v{sc.versjon}/ATTRIBUTION.md" target="_blank" rel="noopener">Kreditering av ikoner, skrifter og annet materiale</a></li>
  </ul>

  <h3>Kontroll av STEP-filer</h3>
  <p>
    STEP-eksporter leses og kontrolleres med <a href="https://dev.opencascade.org" target="_blank" rel="noopener">Open CASCADE Technology</a>, som er åpen kildekode under LGPL 2.1 med Open CASCADEs unntak.
  </p>

  <h3>Hugren</h3>
  <p>Agentene bruker språkmodellene {[...new Set([okt.meg!.hugr.modell, ...okt.meg!.hugr.modeller])].join(' og ')} gjennom Opper. Når en agent arbeider, sendes det du skriver og opplysninger om designet dit: parametere, steg, mål og bilder. Bruker du ikke agentene, sendes ingenting til modellene.</p>
  <p>Samtalene lagres hos Cadifai. Alle i firmaet ditt med tilgang til Cadifai 3D-CAD kan lese samtalene om prosjektene til firmaet. Bare du kan fortsette eller slette dine egne.</p>
</Dialog>

<style>
  h3 {
    font-size: 13px;
    text-transform: uppercase;
    letter-spacing: 0.5px;
    margin: 20px 0 6px;
  }
  p {
    margin: 0 0 8px;
  }
  ul {
    margin: 0;
    padding-left: 20px;
  }
</style>
