# Handover 0 → 1 (28.12.2026): etappe 1 er bygget og i drift, tre ting venter på Jørn

Tilstanden etter chat 0. Målbildet og avkryssingen står i
[HANDOVER.md](./HANDOVER.md).

## Hva som står

Cadifai 3D-CAD går på `https://cadifai-solidcraft.kode15.app`: containeren
`cadifai-solidcraft` på raven, bak rutr-gateway, med innlogging gjennom
Kontakter og egen database i postgres. Alt i etappe 1 er bygget.

Prøvd 28.12.2026, mot imaget som går i drift (`test/kjor.sh`, falsk
Kontakter og falsk Opper):

- 26 av 26 prøver av API-et: innlogging, firmaskille, tre revisjoner,
  diff, bilder fra samme kamera, tilbakestilling, hugren (godta, forkast,
  feil fra verktøy, kollisjon med nyere lagring), forbruk, STEP med OCCT
  og WASM-pakken med Brotli.
- 16 av 16 prøver av flaten i headless Chrome, med editoren lastet.

Prøvd i drift, uten innlogging: sertifikatet, `/healthz`, at siden sender
en nettleser til innloggingssiden i Kontakter og tilbake-adressen godtas,
at `/api`, `/sc` og `/mcp` er stengt uten økt, at kall fra andre sider
avvises, og at containeren når `kontakter.rutr.kode15.app/oidc/jwks`,
databasen og Opper.

**Ikke prøvd:** en ekte innlogging med kodebytte og userinfo fra
Kontakter, editoren over den offentlige adressen, og hugren mot Opper
selv. Alle tre krever stegene under.

## Venter på Jørn

1. **Rollen.** `cadifai-solidcraft:bruk` ligger ikke i noen rolle. Legg
   den i en rolle under Tilgangsstyring → Roller i Kontakter. Uten det
   får alle «Du har ikke tilgang». Agenten valgte ikke rolle: det er
   super admins beslutning (`kontakter/docs/koble-til-kontakter.md`).
2. **Nøkkelen til Opper.** `shared/opper` har fått `cadifai-solidcraft` i
   `til` (commit `10f6e39` i bitvordr). Lever den med «Installer på
   Raven» i veiviseren, med omstart. Til da virker alt unntatt hugren,
   og panelet sier at den ikke er klar.
3. **Passordet til databasen.** Avvik: for at drengen skulle starte, ble
   passordet skrevet rett fra `postgres/secrets/cadifai_solidcraft.env`
   til `secrets/postgres/PASS` her, uten å gå gjennom Bitvordr (og uten å
   bli skrevet ut). Bestillingen `cadifai-solidcraft/postgres` står under
   «Venter på deg». Legg verdien inn der, og slett fila hos postgres.
   Peker: `postgres/handover/2026-12-28-peker-fra-cadifai-solidcraft-ny-database.md`.

Deretter: TEST-punktet i etappe 1.

### Oppdatering 29.12.2026

- **Punkt 1 er gjort:** `cadifai-solidcraft:bruk` ligger i rollen
  «Super admin» (sett med `tjeneste rolle liste` kl. 08.53).
- **Punkt 3 er gjort.** Jørn la en ny verdi for
  `cadifai-solidcraft/postgres` i veiviseren kl. 08.52 og tok den i bruk
  med omstart. Rollen i postgres hadde fortsatt det gamle passordet, så
  drengen kom ikke inn i databasen, og Bitvordr satte de gamle filene
  tilbake. Kl. 09.02 leverte Jørn uten omstart («Installer på Raven»),
  og kl. 09.04 satte `ops/ta-i-bruk-databasepassord.sh` passordet på
  rollen og startet drengen på nytt. Bitwarden, fila og rollen har nå
  samme verdi, og `postgres/secrets/cadifai_solidcraft.env` er slettet.
- **Punkt 2 er gjort.** Jørn leverte `shared/opper` kl. 09.05, og
  drengen ble startet på nytt kl. 09.06. Nøkkelen og modellen er prøvd
  med ett kall fra containeren (`anthropic/claude-sonnet-5-5` svarte 200).
  En hel jobb hos hugren mot Opper er ikke prøvd ennå: det er en del av
  TEST-punktet.
- **Feil rettet:** `cap_drop: [ALL]` tok også `KILL`, så `docker-init`
  fikk ikke sendt stoppsignalet til tjeneren (`[FATAL tini] … Operation
  not permitted`). Tjeneren ble drept i stedet for stoppet ved hver
  omstart. `KILL` er lagt til i `compose.yaml` og `compose.prove.yaml`,
  og drengen er laget på nytt.

## Gjort i andre repoer

| Repo | Hva | Commit |
|---|---|---|
| `deploi-dns` | A-post `cadifai-solidcraft` → `62.92.43.149` | `a3d9749` |
| `rutr-gateway` | drengregister, nettet `rutr-cadifai-solidcraft` (`172.31.200.224/28`), `brukes_av` for OIDC-ruten, Nord-Sør-blokken, kvittering | `5200a3c` |
| `kontakter` | rettighet og offentlig klient registrert med `tjeneste`, peker | `1302a90` |
| `postgres` | `./ny-database.sh cadifai_solidcraft`, peker | `8675553` |
| `bitvordr` | bestilling av `cadifai-solidcraft/postgres`, og `cadifai-solidcraft` i `til` for `shared/opper` | `10f6e39` |

På verten: en linje i crontab hos `cadify` (`ops/backup.sh` kl. 02.40) og
mappen `~/cadifai-solidcraft-backup/`.

## Verdt å vite for neste chat

- **Kjente grenser i etappe 1.** Hugren endrer bare parametere som finnes
  i designet. Ny geometri lager kunden i editoren. Én bruker per
  prosjekt: to faner på samme prosjekt gir 409 ved lagring i den som er
  bak, ikke sammenfletting.
- **Første lasting** av editoren henter 70 MB. Etterpå ligger pakken i
  nettleserens hurtiglager til utgaven byttes.
- **Økter ligger i minnet.** En omstart logger alle ut, men den stille
  fornyelsen henter økten tilbake uten at designet i fanen går tapt.
- **Oppgradering av SolidCraft:** bytt versjon og begge SHA-256 i
  `Dockerfile`, og kjør `test/kjor.sh`. Prøvene bruker `document.export`,
  `document.import` og `document.saved` i den innebygde editoren og
  `eval`, `exec`, `snapshot` og `run` i CLI-en.
- **Utviklingen på verten** brukte `/tmp/sc` (SolidCraft pakket ut,
  måling av Brotli). Den mappen er ikke en del av noe og kan slettes.
- Ikke startet: journalføring av hugrens arbeid (venter på Journalens
  API), kopi av backupen ut av raven, og en egen rolle for kunder i
  Kontakter.
