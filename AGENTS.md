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
- Hemmeligheter kommer fra Bitvordr til `secrets/` og havner aldri i git,
  chat eller logg.
- Synlig tekst og commit-meldinger på norsk bokmål (norm «språk»).
