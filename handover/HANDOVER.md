# Cadifai SolidCraft — Handover 0 (etappe 1)

Levende spesifikasjon etter norm «handover»: hvert punkt krysses av når det
er levert. Kilden er Jørns versjon 28.12.2026
([docx](./2026-12-28%20Cadifai%20SolidCraft%20Handover%200.docx)); dette
dokumentet er fasiten herfra.

Planleggingsdokument for en ny drengr: Cadifai SolidCraft, en ferdig
konfigurert web-tjeneste (SaaS) for parametrisk 3D-CAD med AI-agenter og
git-revisjon. Tjenesten er en drengr med en assisterende hugr (norm «hugr»).
Grunnlaget er utkastet «2026 12 28 SolidCraft integrert Cadifai web tjeneste
arkitektur DRAFT» etter to MythBusters-runder samme dag.

## 1. Hva tjenesten er

Kunden logger inn med passkey, åpner et prosjekt og modellerer i nettleseren.
3D-modellen kjører lokalt på kundens egen maskin (SolidCraft kompilert til
WebAssembly, tegnet med WebGPU eller WebGL2) — ingen videostrøm, ingen WebRTC.
Hver lagring er en git-commit i prosjektets repo, slik at revisjoner, diff og
tilbakestilling er kjernen i produktet. Tyngre jobber gjøres av drengens
assisterende hugr på serveren, som leverer forslag som git-grener kunden
godtar eller forkaster.

## 2. Beslutninger (låst 28.12.2026)

| # | Beslutning |
|---|---|
| 1 | Ingen WebRTC. All 3D-visning skjer i kundens nettleser med solidcraft-web. Selkies, GStreamer, NVENC, coturn og GPU-deling for GUI-økter utgår. |
| 2 | Én bruker per prosjekt. Alt flerbruker-samarbeid (synk, låsing, tilstedeværelse) utgår i etappe 1. |
| 3 | Git er kjernen. Editoren kjøres som innebygget editor (`?embed=editor`) uten lagring i nettleseren; vertssiden henter og lagrer designet som JSON-tekst (`document.export` / `document.saved` / `document.import`), og backenden committer det i prosjektrepoet. |
| 4 | Agentene er drengens assisterende hugr (norm «hugr»): vekkes av kundens melding i flaten og når bare verktøyene drengens EGEN MCP-tjeneste gir den (i Rust-backenden: fast verktøyliste som `endre_parameter`, `lag_variant`, `bilde`, `eksporter_step`), aldri SolidCraft direkte, filer, terminal, git eller `docker.sock`. SolidCraft kjører headless (`solidcraft-cli`) i prosjektets worktree som intern motor bak verktøyene. Backenden eier git og leverer resultatet som en gren. Den kritiske handlingen (Godta) er kundens knapp. Ingen agentstyring av nettleserfanen i etappe 1. |
| 5 | Innlogging via drengen Kontakter (OIDC med kode og PKCE, passkey med SMS-kode som reserve). Ingen egen passkey-tjeneste, ingen egne brukere eller passord. |
| 6 | Kunde = firma i Kontakter. Firma-id er tenant-id for prosjekter og forbruk. Firma-admin gir sine egne folk tilgang. Én rettighet: `cadifai-solidcraft:bruk`. |
| 7 | Tjenesten ligger på `cadifai-solidcraft.kode15.app` (passkeyene er bundet til `kode15.app`). Eget Cadifai-domene krever egen RP-ID og tas senere. |
| 8 | All modelltilgang via Opper, slik normen krever (Opper = modellbroker; Jørn ønsker en skybasert aggregator). OmniRoute utgår. Forbruk tagges med firma og logges. |
| 9 | Én drengr, ingen dynamiske containere. Headless-arbeidere er prosesser inne i drengen med én git worktree hver. Ingen Docker-socket. |
| 10 | Inngang via `rutr-gateway` (norm «rutr»/«eksponering»). Caddy i drengen utgår; drengen serverer selv WASM-pakken forhåndskomprimert (Brotli). |
| 11 | Versjonslåsing: SolidCraft (web og CLI) pinnes til samme testede release-tag. Aldri nightly i drift. |
| 12 | OpenCascade (OCCT) kontrollerer STEP-eksporter før de merkes produksjonsklare. QCAD og 2D-tegninger venter til senere etapper. |

## 3. Arkitektur

| Lag | Komponent | Rolle |
|---|---|---|
| Frontend | Svelte 5 + TypeScript | Prosjektliste, revisjonsliste, diff-visning, agentpanel og vertssiden rundt den innebygde editoren. |
| CAD i nettleser | solidcraft-web (MIT/Apache-2.0) | Modellering på kundens GPU. Kjøres med `?embed=editor` fra samme opprinnelse som vertssiden. |
| Backend | Rust (axum), som Kontakter | OIDC-klient mot Kontakter, prosjekter, git-operasjoner, hugrens MCP-tjeneste (fast verktøyliste), agentkø og forbrukslogg. |
| CAD på server | solidcraft-cli (headless, intern) | Motoren bak drengens MCP-verktøy, bilder til diff og eksport. Eksponeres aldri direkte for hugren. |
| Geometrikontroll | OCCT | Sjekk av STEP-eksport før godkjenning. |
| Hugr | Assisterende hugr i drengen | Resonnerer via Opper og modellerer bare gjennom drengens egne MCP-verktøy. |
| Modeller | Opper (sky, proprietær) | Hugrens modelltilgang og kostnadssporing (norm «hugr»/«stack»). |
| Identitet | Kontakter (drengr) | Passkey/SMS, firma, roller, rettighet. |
| Database | postgres (drengr) | Prosjektregister og forbrukslogg. Designene bor i git, ikke i databasen. |
| Versjonskontroll | Git (ett repo per prosjekt) | Revisjoner, grener for agentforslag, diff og tilbakestilling. |
| Inngang | rutr-gateway | TLS, navn og tilgangsmodus for Nord-Sør. |

Lisensmerknad: koden i SolidCraft er MIT/Apache-2.0, men navn og logo er
beskyttet (LICENSE-BRAND). Tjenesten lanseres som Cadifai med egne ikoner og
kreditering etter ATTRIBUTION.md. Stacken er ikke «100 % open source»: Opper
er en lukket skytjeneste, men er normens modellbroker.

## 4. Arbeidsflyten i etappe 1

**Lagre, revisjoner og tilbakestilling**

- Lagre: vertssiden kaller `document.export`, sender JSON-teksten til
  backenden, som skriver fila og committer med kundens navn som forfatter.
  Deretter `document.saved`.
- Revisjoner: `git log` for prosjektet, vist som liste med tid, forfatter og
  melding.
- Åpne en revisjon: `git show` av fila, lastet inn med `document.import`.
- Tilbakestille: ny commit med innholdet fra en eldre revisjon (historikken
  skrives aldri om).

**Diff**

- Tekstdiff av JSON-en mellom to revisjoner: parametere og tidslinjesteg.
- Visuell diff: `solidcraft-cli` lager bilde av begge revisjonene fra samme
  kamera, vist side om side.

**Agentforslag**

- Kunden beskriver en jobb i agentpanelet (variant, endring, eksport).
- Backenden lager en git worktree på ny gren og vekker hugren. Hugren
  resonnerer via Opper og kaller drengens MCP-verktøy; backenden utfører dem
  med `solidcraft-cli` i worktreen og committer.
- Resultatet vises som forslag med diff mot hovedgrenen. Godta = merge,
  forkast = slett grenen.

**Innlogging**

- Standard OIDC mot `https://kontakter.kode15.app`; kodebytte, userinfo og
  nøkler over Øst-Vest (`kontakter.rutr.kode15.app`).
- Tilgang hentes fra userinfo og spørres på nytt etter `sjekk_sekunder`;
  `gyldig_til` håndheves. «Logg ut» går alltid via Kontakter.

## 5. Etappeplan

### Etappe 1 — én kunde, ett prosjekt, revisjoner og ett agentforslag

- [ ] Repo og drengr `cadifai-solidcraft` opprettet (norm «bestilling» for
      repo), AGENTS.md og handover/ fra dag én.
- [ ] SolidCraft-release valgt og pinnet; solidcraft-web bygget og servert av
      drengen (Brotli, `Cache-Control: immutable` på versjonerte filer).
      Størrelsen på WASM-pakken målt.
- [ ] Drengregister-oppføring og rute i `rutr-gateway`; A-post i `deploi-dns`.
- [ ] Kontakter: rettighet `cadifai-solidcraft:bruk` og klient registrert
      (`--av cadifai-solidcraft`); super admin legger rettigheten i en rolle;
      drengen i `brukes_av` for OIDC-ruten.
- [ ] Prosjektliste per firma; nytt prosjekt oppretter git-repo.
- [ ] Innebygd editor med lagre-til-git, revisjonsliste, åpne revisjon og
      tilbakestilling.
- [ ] Tekstdiff og visuell diff mellom to revisjoner.
- [ ] Drengens MCP-tjeneste med første verktøyliste (endre parameter,
      variant, bilde, STEP-eksport).
- [ ] Ett hugr-forslag ende til ende: worktree + hugr (drengens MCP + Opper)
      → gren → godta/forkast.
- [ ] Forbrukslogg per firma i postgres.
- [ ] OCCT-kontroll av STEP-eksport.
- [ ] **TEST:** Jørn logger inn med passkey, lager en del, lagrer tre
      revisjoner, ser diff, ruller tilbake, ber agenten om en variant og
      godtar den — alt synlig i git.

### Senere etapper (ikke planlagt i detalj)

- Agentstyring av åpen fane (bro via WebSocket med fast kommandoliste).
- Flerbruker-samarbeid.
- Eget Cadifai-domene og egen innloggingsprofil.
- QCAD / 2D-tegninger.
- Fakturering ut fra forbruksloggen.

## 6. Avklaringer første chat må gjøre

- Hvor prosjektrepoene bor: lokale bare-repoer i drengen, eller
  GitHub-repoer på en Cadifai-konto via `kode15-raven-git` (gir backup og
  innsyn, koster API-kall).
- Backup-regime for prosjektrepoene (norm «container»: drengen definerer det
  selv).
- Hvilken modell og hvilke budsjettrammer i Opper for hugren.
- Hugrens kjøretid: Zoo Code koblet direkte (godkjent unntak i norm «hugr»,
  som `blogeditor`) eller en tynn løkke i Rust-backenden — dokumenteres i
  repoet.
- Journalføring av hugrens arbeid når Journalens API er klart (norm
  «journalføring»).
- Om `solidcraft-cli` trenger GPU for bildene (`--render-gpu`) eller om CPU
  holder.

## 7. Kjent risiko (akseptert)

- SolidCraft er ung: opprettet 07.10.2026, v0.26, mange åpne saker. Pinning
  og OCCT-kontroll er forsikringen.
- Nettleseren må støtte WebGPU eller WebGL2; ytelse avhenger av kundens
  maskin.
- Kontakter er felles register for KODE15-adgang og eksterne kunder;
  firma-admin kan bare gi rettigheter hen har selv.
- Passkeyene er bundet til `kode15.app`; innloggingssiden er KODE15, ikke
  Cadifai.
- Raven er enkelt feilpunkt (norm «rutr»).
- Kontakter med passkey som innlogging: Confirmed for etappe 1, med forbehold
  om domene.

## 8. Referanser

- SolidCraft: github.com/tangency-labs/solidcraft, `docs/browser-api.md`
  (embed-editor og `document.export`/`import`), `docs/mcp.md` (headless).
- Kontakter: `~/dev/kontakter/docs/koble-til-kontakter.md` (OIDC,
  rettigheter, utlogging).
- Normene: `~/dev/raven-platform/README.md` (container, hugr, rutr,
  eksponering, stack, bestilling, journalføring, handover). Mal for
  assisterende hugr: `~/dev/blogeditor`.
- Erfaring: «Erfaringsoverføring Studio15 LIGHT» og
  Skjermsamling-overføringen.
