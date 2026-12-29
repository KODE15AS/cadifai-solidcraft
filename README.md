# cadifai-solidcraft

Cadifai 3D-CAD: parametrisk 3D-CAD i nettleseren, med git-revisjon og en
assisterende hugr. Kunden modellerer på sin egen maskin (SolidCraft som
WebAssembly), og hver lagring er en git-commit i prosjektets repo. Agentene
arbeider i samtale med kunden, i designet kunden har åpent. Innlogging med
passkey gjennom Kontakter.

Spesifikasjon og status: [handover/HANDOVER.md](handover/HANDOVER.md).

## Lenker

| Hva | Tilgang | URL |
|---|---|---|
| Cadifai 3D-CAD (krever innlogging i Kontakter og rettigheten `cadifai-solidcraft:bruk`) | 🌐 Offentlig | https://cadifai-solidcraft.kode15.app |
| Helsesjekk | 🌐 Offentlig | https://cadifai-solidcraft.kode15.app/healthz |
| Helsesjekk på raven (alt annet svarer 403 herfra) | 🔒 Kun lokalt på raven | http://127.0.0.1:8520/healthz |
| Dette repoet på GitHub | 🌐 Offentlig (krever innlogging) | https://github.com/KODE15AS/cadifai-solidcraft |
| SolidCraft (motoren, MIT/Apache-2.0) | 🌐 Offentlig | https://github.com/tangency-labs/solidcraft |
| Opper (modellene til hugren) | 🌐 Offentlig (krever innlogging) | https://platform.opper.ai |

🌐 Offentlig — kan nås fra internett. 🔒 Kun lokalt — bare på raven.

## Hva dette er

En drengr: ett repo, én container (`cadifai-solidcraft`), låst til raven
(prosjektrepoene ligger i `data/`).

| Del | Hvor | Hva |
|---|---|---|
| Flaten | `flate/` | Svelte 5 og TypeScript, Cadify web-profil. Prosjektliste, vertssiden rundt editoren, samtalen, revisjoner, diff, forslag, eksport og forbruk. |
| Tjeneren | `tjener/` | Rust (axum). Innlogging gjennom Kontakter, prosjekter, Git, diff, bilder, STEP, øktene, MCP-tjenerne og veien til Opper. |
| Editoren | `/sc/<utgave>/` | `solidcraft-web`, uendret, som innebygd editor (`?embed=editor`) fra samme opphav. Lagrer ingenting i nettleseren. |
| Motoren på tjeneren | `solidcraft-cli` | Headless: mål, bilder, parameterendringer og STEP. Nås bare gjennom verktøyene til tjeneren. |
| Geometrikontrollen | `occt/` | `occt-kontroll` leser STEP-fila med OpenCascade 7.8 før eksporten merkes produksjonsklar. |
| Agentene | `hugr/agenter.json`, `hugr/regler/` | Assisterende hugr (norm «hugr») på Zoo Code i code-server, én per innlogget kontakt. Fasiten for agentene, og reglene deres. |
| Forslagene | `hugr/hugr.md`, `tjener/src/hugr.rs` | Løkka fra etappe 1: varianter på en egen gren. |

### Lagring og revisjoner

Hvert prosjekt er ett bare Git-repo: `data/prosjekter/<firma-id>/<prosjekt-id>.git`,
med designet som `design.json` på grenen `main`. Firma-id fra Kontakter er
leietakeren. Prosjektregisteret og forbruksloggen ligger i databasen
`cadifai_solidcraft` i drengen `postgres`. Designene ligger bare i Git.

- **Lagre** (`Ctrl+S`): vertssiden henter designet med `document.export`,
  tjeneren committer med personen som forfatter, og siden kvitterer med
  `document.saved`. Har grenen flyttet seg siden designet ble åpnet,
  svarer tjeneren 409, og ingenting overskrives.
- **Tilbakestille** lager en ny commit med innholdet fra en eldre
  revisjon. Historikken skrives aldri om.
- **Diff**: parametere og steg sammenlignet felt for felt, målene til
  legemene, tekstdiff av JSON-en, og bilder av begge revisjonene fra samme
  kamera (side om side eller med glider).

### Agentene

Samtalen til venstre for editoren er Zoo Code. Åtte agenter står over
skrivefeltet: Dirigent (standard, deler ut arbeidet), Modellering, Endring,
Plate, Samling, Kontroll, Variant og Produksjon. De utfører kommandoer i
fanen kunden har åpen, med den samme angrehistorikken. «Angre agentens siste
endring» tar hele det siste kallet. **Lagre** er kundens knapp: ingen agent
har et verktøy for det.

```
samtalen (Zoo Code)  →  /mcp/<merke>/<tjener>  →  køen i tjeneren  →  fanen: window.solidcraft
                     →  /intern/opper/<merke>  →  Opper (nøkkelen legges på av tjeneren)
```

- **Skillet mellom kunder:** hver kontakt har sin egen code-server, som egen
  systembruker, uten nett til annet enn tjeneren. En liten forelder med root
  (`tjener/src/forelder.rs`) starter og stopper dem. Høyst 12 samtidig
  (`MAKS_OKTER`), og en økt stoppes fem minutter etter at siste fane er lukket.
- **Hva agentene kan:** en tillatt-liste i `tjener/src/verktoy.rs`. Ingen
  filer, terminal, git eller nett. Dirigent, Kontroll og Produksjon leser bare.
- **Samtalene** ligger i `data/samtaler/<firma>/<kontakt>/`, med et register i
  databasen. Alle i firmaet kan lese samtalene om et prosjekt. Bare kontakten
  selv kan fortsette eller slette sine.
- **Forbruket** logges per kall med firma, person, prosjekt og samtale.
  Rammen er 5 000 000 tokens per firma per måned, felles med forslagene.

Zoo Code er koblet direkte, etter unntaket i norm «hugr». Tilpasningene og
hvordan de prøves, står i [docs/erfaringsoverforing.md](docs/erfaringsoverforing.md).

### Forslag på en gren

Løkka fra etappe 1 lager varianter uten å røre det kunden har åpent. Den vekkes av meldingen fra kunden, arbeider i en egen gren
(`forslag/<id>`) i et eget arbeidstre, og kaller MCP-tjeneren på
`127.0.0.1:8520/mcp` med nøkkelen til jobben. Verktøyene er faste:

| Verktøy | Hva |
|---|---|
| `les_design` | parametere, steg og legemer med mål |
| `endre_parameter` | ett mål, committet i forslaget |
| `lag_variant` | flere mål samlet, med navn |
| `bilde` | bilde av forslaget slik det står |
| `eksporter_step` | STEP AP242, kontrollert med OpenCascade |

**Godta** (merge til `main`) og **Forkast** (grenen slettes) er kundens
knapper. `/mcp` svarer bare kall fra containeren selv, og bare med
nøkkelen til en jobb som går.

Modell og rammer settes i `compose.yaml`: `anthropic/claude-sonnet-5-5`
gjennom Opper, høyst 200 000 tokens per jobb, 14 runder og seks minutter,
og 5 000 000 tokens per firma per måned. Forbruket logges per kall i
tabellen `forbruk` med firma, person og prosjekt, og vises under
«Forbruk». Hugrens arbeid journalføres når Journalens API er klart (norm
«journalføring»).

### SolidCraft er pinnet

Web og CLI hentes fra samme release (`v0.76.0`) i `Dockerfile` og sjekkes
mot SHA-256 fra releasen. Aldri nightly. Oppgradering: bytt versjon og
begge summene i samme commit, og kjør `test/kjor.sh` før drift.

WASM-fila er 300 MB ukomprimert og 70 MB med Brotli (kvalitet 11). Den
ligger ferdig komprimert i imaget, under `/sc/0.76.0/`, med
`Cache-Control: immutable`. Kunden laster den ned én gang per utgave.
Bildene på tjeneren tegnes på CPU (`SOLIDCRAFT_GPU=cpu`); GPU trengs ikke.

Navnet og logoen SolidCraft er beskyttet (`LICENSE-BRAND`). Tjenesten
heter Cadifai, har egne ikoner og krediterer motoren under «Om» i
flaten, med lisensene servert fra pakken.

## Innlogging og tilgang

Offentlig OIDC-klient hos Kontakter (kode og PKCE, ingen hemmelighet),
etter `kontakter/docs/koble-til-kontakter.md`. Koden står i
`tjener/src/innlogging.rs`.

- Nettleseren går til `https://kontakter.kode15.app`. Tjeneren henter
  token, userinfo og nøkler over Øst-Vest (`http://kontakter.rutr.kode15.app`).
- Én rettighet: `cadifai-solidcraft:bruk`. Super admin bestemmer hvilken
  rolle den ligger i. `gyldig_til` håndheves, og tilgangen spørres på
  nytt etter `sjekk_sekunder`.
- Økten ligger i minnet og varer høyst én time. Den fornyes stille
  (`prompt=none`) før den går ut, så et design som ikke er lagret, ikke
  går tapt. En omstart logger alle ut.
- «Logg ut» går via `oidc/logout` i Kontakter.
- Tjeneren slipper bare inn kall fra rutr-gateway på nettet
  `rutr-cadifai-solidcraft` (`RUTR` i `compose.yaml`). Kall som endrer
  noe, må ha tjenestens egen adresse som `Origin`.

## Kjøre og sjekke

```sh
./sjekk.sh                                    # enhetsprøver, typer og syntaks
docker build -t cadifai-solidcraft:prove .    # første bygg: ti minutter, mest Brotli
test/kjor.sh                                  # API-et, flaten, samtalen og skillet
curl -fsS http://127.0.0.1:8520/healthz
docker logs -f cadifai-solidcraft
```

### Oppdatering

Vilkårene står i `AGENTS.md`. Imaget som er prøvd, er det som settes i drift:

```sh
test/kjor.sh && ops/backup.sh \
  && docker tag cadifai-solidcraft:prove cadifai-solidcraft:latest \
  && docker compose up -d --no-build --wait
```

`test/kjor.sh` starter sin egen container av `cadifai-solidcraft:prove`
(`compose.prove.yaml`) med falsk Kontakter, falsk Opper og en database i
minnet. Den rører ikke drift og koster ingenting hos Opper.

Hemmelighetene leveres av Bitvordr til `secrets/` (ikke i Git):

| Par | Filer | Hva |
|---|---|---|
| `cadifai-solidcraft/postgres` | `secrets/postgres/USER`, `PASS` | databasen `cadifai_solidcraft` |
| `shared/opper` | `secrets/opper/TOKEN-NAME`, `TOKEN-VALUE` | modellene til hugren |

**Passordet til databasen byttes i tre steg**, fordi det står både i fila
og på rollen i `postgres`: lagre den nye verdien i Bitvordr, trykk
«Installer på Raven» på raden i `https://bitvordr.kode15.app` (uten
omstart), og kjør `ops/ta-i-bruk-databasepassord.sh`. «Lagre og ta i
bruk» med omstart virker ikke for dette paret: tjeneren kommer ikke inn
i databasen med den nye verdien, og Bitvordr setter den gamle tilbake.

Uten nøkkelen til Opper virker alt unntatt hugren, og flaten sier det.
Nøklene leses ved oppstart, som root, fra `/hemmelig`. Så gir tjeneren
fra seg root, og verken `solidcraft-cli` eller noe annet den starter, når dem.

## Backup

- **Prosjektrepoene:** `ops/backup.sh` hver natt kl. 02.40 (cron hos
  `cadify`). Ett arkiv med alle repoene, kryptert med age, i
  `~/cadifai-solidcraft-backup/`, beholdt i 30 dager. Gjenoppretting står
  øverst i skriptet.
- **Samtalene:** samme skript, i et eget arkiv. De pakkes ut som root, fordi
  hver kontakt eier sine egne filer.
- **Databasen:** `postgres/backup-db.sh` (drengen `postgres`), samme natt
  og samme nøkkel.
- Bilder, eksporter og arbeidstrær (`data/bilder`, `data/eksport`,
  `data/arbeid`) er ikke med. De lages på nytt fra Git.

Backupen ligger på samme maskin som dataene. Kopi ut av raven følger
regimet for `postgres` og `mariadb` når det kommer.
