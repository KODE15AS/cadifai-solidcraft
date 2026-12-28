<script lang="ts">
  // Egne strekikoner. Ikonene til SolidCraft brukes bare inne i editoren.
  const baner: Record<string, string> = {
    tilbake: 'M15 5l-7 7 7 7',
    lagre: 'M5 4h11l3 3v13H5zM8 4v5h7V4M8 20v-6h8v6',
    historikk: 'M4 12a8 8 0 1 0 2.5-5.8M4 5v4h4M12 8v4l3 2',
    hugr: 'M12 3l1.8 4.6L18 9l-4.2 1.4L12 15l-1.8-4.6L6 9l4.2-1.4zM18 15l.9 2.1L21 18l-2.1.9L18 21l-.9-2.1L15 18l2.1-.9z',
    eksport: 'M12 4v11M8 11l4 4 4-4M5 19h14',
    diff: 'M7 4v16M4 7l3-3 3 3M17 20V4M14 17l3 3 3-3',
    kryss: 'M6 6l12 12M18 6L6 18',
    pluss: 'M12 5v14M5 12h14',
    angre: 'M9 7L4 12l5 5M4 12h11a5 5 0 0 1 0 10h-2',
    aapne: 'M4 6h6l2 2h8v10H4zM4 10h16',
    hake: 'M5 12l5 5 9-10',
    stopp: 'M7 7h10v10H7z',
    bruker: 'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 20c1.5-3.5 4.5-5 8-5s6.5 1.5 8 5',
    send: 'M4 12l16-8-6 16-3-7z',
    blyant: 'M4 20l4-1L19 8l-3-3L5 16zM14 7l3 3',
    soppel: 'M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13',
    info: 'M12 8v.01M12 11v5M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z',
    panel: 'M4 5h16v14H4zM14 5v14',
    kube: 'M12 3l8 4.5v9L12 21l-8-4.5v-9zM12 12l8-4.5M12 12v9M12 12L4 7.5',
  }
  let { navn, storrelse = 18 }: { navn: string; storrelse?: number } = $props()
</script>

<svg width={storrelse} height={storrelse} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d={baner[navn] ?? ''} />
</svg>
