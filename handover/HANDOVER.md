# Cadifai SolidCraft — spesifikasjon og etappeplan

Levende spesifikasjon etter norm «handover»: hvert punkt krysses av når det
er levert. Kilden er Jørns versjon 28.12.2026
([docx](./2026-12-28%20Cadifai%20SolidCraft%20Handover%200.docx)); dette
dokumentet er fasiten herfra. Etappe 1 og 2 er bygget og i
drift, og TEST-punktene gjenstår ([Etappeplan](#5-etappeplan)).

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

Etappe 2 endrer beslutning 4: agenten arbeider i den åpne fanen, og hugren
bygges på Zoo Code (beslutning E3 og E4 under etappe 2). Resten står.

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

Status 29.12.2026: bygget, prøvd og i drift på
`https://cadifai-solidcraft.kode15.app`. De tre tingene som ventet på
Jørn etter chat 0, er gjort
([tilstanden etter chat 0](./2026-12-28-handover-0-til-1.md)). TEST-punktet
er delvis gjort, se [tilstanden etter chat 1](./2026-12-29-handover-1-til-2.md).

- [x] Repo og drengr `cadifai-solidcraft` opprettet (norm «bestilling» for
      repo), AGENTS.md og handover/ fra dag én.
- [x] SolidCraft-release valgt og pinnet (`v0.76.0`, web og CLI, sjekket
      mot SHA-256 i `Dockerfile`); solidcraft-web servert av drengen
      (Brotli, `Cache-Control: immutable` på versjonerte filer).
      Størrelsen på WASM-pakken målt: 300 MB ukomprimert, 70 MB med
      Brotli 11 (82 MB med 9).
- [x] Drengregister-oppføring og rute i `rutr-gateway` (commit `5200a3c`
      der); A-post i `deploi-dns` (commit `a3d9749` der).
- [x] Kontakter:
  - [x] rettighet `cadifai-solidcraft:bruk` og offentlig klient registrert
        (`--av cadifai-solidcraft`);
  - [x] super admin har lagt rettigheten i rollen «Super admin»
        (29.12.2026);
  - [x] drengen i `brukes_av` for OIDC-ruten.
- [x] Prosjektliste per firma; nytt prosjekt oppretter git-repo.
- [x] Innebygd editor med lagre-til-git, revisjonsliste, åpne revisjon og
      tilbakestilling.
- [x] Tekstdiff og visuell diff mellom to revisjoner.
- [x] Drengens MCP-tjeneste med første verktøyliste (`les_design`,
      `endre_parameter`, `lag_variant`, `bilde`, `eksporter_step`).
- [ ] Ett hugr-forslag ende til ende: worktree + hugr (drengens MCP + Opper)
      → gren → godta/forkast. Bygget, og prøvd ende til ende mot falsk
      Opper. Mot Opper selv har Jørn kjørt tre jobber 29.12.2026: hugren
      leste designet og svarte, men ingen av dem endret noe, så «Godta»
      er ikke prøvd i drift.
- [x] Forbrukslogg per firma i postgres.
- [x] OCCT-kontroll av STEP-eksport (OpenCascade 7.8).
- [ ] **TEST:** Jørn logger inn med passkey, lager en del, lagrer tre
      revisjoner, ser diff, ruller tilbake, ber agenten om en variant og
      godtar den — alt synlig i git. Gjort 29.12.2026: innlogging, en del
      og tre revisjoner (synlige i git). Ikke sett: diff, tilbakestilling
      og en godtatt variant.

### Etappe 2 — hugren i samtale ved siden av editoren, som i Blogeditor

Status 29.12.2026: bygget, prøvd mot falsk Kontakter og falsk Opper, og i
drift. TEST-punktet gjenstår: ingen hel samtale er kjørt med ekte modeller
([tilstanden etter chat 2](./2026-12-29-handover-2-til-3.md)). Bakgrunnen
for beslutningene står i [handover 1 → 2](./2026-12-29-handover-1-til-2.md).

**Beslutninger**

| # | Beslutning | Hvem |
|---|---|---|
| E1 | Flaten bygges som i `blogeditor`: samtalen med agenten til venstre (en tredjedel, skillet kan dras) og editoren til høyre. | Jørn |
| E2 | Grafisk profil er Cadify web-profil (`--cadify-*`, `raven-platform/webprofil-cadify`), også i samtalen. Ingenting av KODE15-profilen til Blogeditor følger med (norm «web-profil»). | Jørn |
| E3 | Hugren bygges på Zoo Code i code-server, som i `blogeditor` og etter norm «hugr». Det erstatter løkka i `tjener/src/hugr.rs` og avklaringen «Hugrens kjøretid» i kapittel 6. | Jørn |
| E4 | Agenten arbeider i kundens åpne fane, med de samme kommandoene og den samme angrehistorikken som kunden. «Lagre» er fortsatt kundens knapp. Det erstatter siste setning i beslutning 4. | Jørn |
| E5 | Agentene er moduser med hver sin regelfil, som i `blogeditor`: SolidCrafts egne veiledninger for agenter, og noen egne. Fasiten er `hugr/agenter.json` og `hugr/regler/`. | Jørn |
| E6 | Samtalene lagres som i `blogeditor`, og i tillegg per kontakt. Alle i firmaet med tilgang til prosjektet kan lese samtalene som gjelder det. | Jørn |
| E7 | Én nøkkel til Opper, den drengen har. Forbruket logges per firma. Ingenting settes opp per kunde: en ny kunde er et firma i Kontakter, som i dag. | Jørn |
| E8 | Hver innlogget kontakt får sin egen code-server, som egen systembruker, med nettet stengt mot alt annet enn tjeneren. Én container, som før (beslutning 9). | Chat 1, etter prøven Jørn ba om |

**Punktene**

Kjøretiden

- [x] code-server og Zoo Code i imaget, pinnet til samme utgaver som
      `blogeditor`, med det blanke UI-et i Cadify-profilen.
- [x] Én code-server per innlogget kontakt, som egen systembruker, startet
      når kontakten åpner et prosjekt, og stoppet når kontakten har gått.
      `test/okt-prove/prov.sh` er prøven på skillet, og den flyttes over
      til det ekte imaget.
- [x] Nettet stengt for øktbrukerne unntatt tjeneren, og `compose.yaml`
      med rettighetene og rammene det krever.
- [x] `/ide/` sendt videre til kontaktens egen code-server, bak økten fra
      Kontakter.
- [x] Veien til Opper gjennom tjeneren (`/intern/opper`), som legger på
      nøkkelen, logger forbruket på firma, person og prosjekt og håndhever
      rammene.

Agentene

- [x] `hugr/agenter.json` og `hugr/regler/felles/` og
      `hugr/regler/<modus>/`. SolidCrafts veiledninger hentes fra den
      pinnede CLI-en når imaget bygges.
- [x] Modusene til Zoo Code lages av fasiten. Hver har bare gruppen `mcp`,
      og de innebygde modusene er skrevet over med tomme.
- [x] MCP-verktøyene for modellering, med de samme navnene som
      SolidCrafts egen MCP-tjener, og bare kommandofamiliene som er
      sluppet gjennom.
- [x] Broen fra verktøyene til den åpne fanen, ett angresteg per kall.
- [x] Agenten kan spørre kunden, og husker samtalen.

Flaten

- [x] Samtalen til venstre og editoren til høyre, med skille som kan dras.
- [x] Valg av agent over skrivefeltet, med Dirigent som standard.
- [x] Lista over samtaler: egne, og de andre i firmaet har hatt om
      prosjektet (bare lesing).

Samtalene

- [x] Ett lager per kontakt, og et register i Postgres med firma, kontakt,
      prosjekt, tid, tokens og kostnad.
- [x] Samtalene med i nattbackupen.

Avslutning

- [ ] Løkka i `hugr.rs` og det gamle hugr-panelet er tatt ut, eller
      beholdt for varianter på en gren (avgjøres med Jørn). Beholdt til
      det er avgjort, under «Forslag».
- [x] `docs/erfaringsoverforing.md` med samme nummer på tilpasningene som
      i `blogeditor`, og README og AGENTS.md oppdatert.
- [x] `test/kjor.sh` dekker samtalen, verktøyene og skillet.
- [ ] **TEST:** Jørn åpner et prosjekt med en plate og ber agenten knekke
      den til en L. Agenten spør om det den ikke vet (kant, høyde,
      K-faktor), gjør knekken mens Jørn ser på, Jørn angrer og gjør om, og
      lagrer. En kollega i samme firma ser samtalen. Forbruket står på
      firmaet.

### Senere etapper (ikke planlagt i detalj)

- Flerbruker-samarbeid.
- Modusen «Fra tegning» (SolidCrafts `conjure`).
- Jobber som går uten at kunden har et vindu åpent.
- Eget Cadifai-domene og egen innloggingsprofil.
- QCAD / 2D-tegninger.
- Fakturering ut fra forbruksloggen.

## 6. Avklaringer, avgjort i chat 0 (28.12.2026)

Jørn ba chat 0 ta alle beslutningene. De kan gjøres om.

| Avklaring | Avgjort |
|---|---|
| Hvor prosjektrepoene bor | Lokale bare-repoer i drengen: `data/prosjekter/<firma-id>/<prosjekt-id>.git`. Ingen API-kall per lagring, ingen nøkler til GitHub i containeren, og kundens design forlater ikke raven. Speiling til GitHub kan komme senere uten å endre modellen. |
| Backup | `ops/backup.sh` hver natt kl. 02.40: ett age-kryptert arkiv med alle repoene i `~/cadifai-solidcraft-backup/`, 30 dager. Databasen tas av `postgres/backup-db.sh`, med samme nøkkel. Begge ligger på raven; kopi ut av maskinen følger regimet for `postgres`. |
| Modell og rammer i Opper | `anthropic/claude-sonnet-5-5`. Høyst 200 000 tokens, 14 runder og seks minutter per jobb, to jobber samtidig, og 5 000 000 tokens per firma per måned. Settes i `compose.yaml`. |
| Hugrens kjøretid | En tynn løkke i Rust-tjeneren (`tjener/src/hugr.rs`), ikke Zoo Code. Hugren trenger bare verktøykall, og uten code-server finnes det verken filer eller terminal å stenge av. Koblingen er dokumentert i README. **Erstattes i etappe 2** (beslutning E3). |
| Journalføring | Venter på Journalens API. Alt hugren gjør, ligger til da i tabellene `forslag` og `forbruk` og i Git. |
| GPU for bildene | Nei. `solidcraft-cli` tegner på CPU (`SOLIDCRAFT_GPU=cpu`), målt til 140 ms for et bilde på 960 × 720 av en enkel del (én plate) i containeren. Store sammenstillinger er ikke målt. |
| Navnet utad | Tjenesten heter «Cadifai 3D-CAD» i flaten. SolidCraft er et beskyttet navn (`LICENSE-BRAND`) og står bare i krediteringen under «Om». Repoet, drengen og adressen heter fortsatt `cadifai-solidcraft`. |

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
