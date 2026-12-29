# AGENTS.md — cadifai-solidcraft

Drengr for Cadifai SolidCraft: parametrisk 3D-CAD i nettleseren med
git-revisjon og en assisterende hugr (norm «hugr»).

## Oppstart for hver chat

1. Les normene i kilden: `/home/cadify/dev/raven-platform/README.md`,
   seksjonen `## RAVEN-normer`.
2. Les `handover/HANDOVER.md` (målbildet og etappeplanen) og siste daterte
   handover i `handover/` (tilstanden). «Les handover» er nok som første
   melding.

## Husregler

- Handoveren er eneste sannhetskilde mellom chatter, ikke chat-hukommelse.
  Kryss av punkter når de er levert, i samme commit som leveransen.
- Hugren når bare verktøyene drengens egen MCP-tjeneste gir den. Den får
  aldri SolidCraft direkte, filer, terminal, git eller `docker.sock`.
- Repo, DNS, brannmur og andre kritiske handlinger følger norm «bestilling».
- **Oppdatering i drift (Jørn 29.12.2026):** Agenten bygger og starter
  `cadifai-solidcraft` på nytt selv, uten bestilling, når `test/kjor.sh`
  og prøven på skillet mellom kontakter er grønne og det er tatt backup.
  Det er et bevisst avvik fra norm «bestilling» for denne drengen.
  Unntaket gjelder bare denne containeren, med rettighetene som står i
  handover 1 → 2. Repo, DNS, brannmur, `rutr-gateway`, rettigheter i
  Kontakter, hemmeligheter, økte kostnadsrammer og sletting av kundedata
  følger fortsatt normen. En omstart logger alle ut. Det som er satt i
  drift, står i handoveren.
- Alt som er lagt rundt Zoo Code, står i `docs/erfaringsoverforing.md`, med
  hvordan det prøves. Les det før Zoo Code, code-server eller SolidCraft
  oppgraderes.
- Hemmeligheter kommer fra Bitvordr til `secrets/` og havner aldri i git,
  chat eller logg.
- Synlig tekst og commit-meldinger på norsk bokmål (norm «språk»).
