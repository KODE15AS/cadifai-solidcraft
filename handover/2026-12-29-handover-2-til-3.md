# Handover 2 → 3 (29.12.2026): etappe 2 er bygget og i drift, ikke prøvd med ekte modeller

Tilstanden etter chat 2. Beslutningene og avkryssingen står i
[HANDOVER.md](./HANDOVER.md).

## 1. Hva som står

Agentene er på plass ved siden av editoren på
`https://cadifai-solidcraft.kode15.app`: samtalen til venstre (Zoo Code i
kontaktens egen code-server), åtte agenter med Dirigent som standard, og
verktøy som arbeider i den åpne fanen. Satt i drift 29.12.2026 kl. 10.54
etter unntaket i `AGENTS.md`, med prøvene grønne og backup tatt først.

| Prøvd mot imaget som gikk i drift (`test/kjor.sh`) | Resultat |
|---|---|
| API-et | 26 av 26 |
| Flaten i headless Chrome | 16 av 16 |
| Samtalen: oppdrag, spørsmål om K-faktor, knekk i editoren, angre og gjøre om, lagre, kollegaens innsyn, to faner | 15 av 15 |
| Skillet mellom tre kontakter i to firmaer | 40 av 40 |

Kontrollert i drift: containeren er frisk, siden og `/ide/` krever
innlogging, `/mcp` og `/intern` er stengt utenfra, nettreglene for øktene
står, og Kontakter nås over Øst-Vest.

## 2. Ikke prøvd

- **En hel samtale med ekte modeller.** Prøvene bruker en falsk Opper med
  fast manus. Begge modellene har svart på ett kall hver mot Opper, men
  ingen har fått et oppdrag i Cadifai. Det kan hende at reglene må justeres.
- **Samtalen i drift med innlogging.** Agenten kan ikke logge inn med
  passkeyen til Jørn.
- **Flere enn tre åpne økter samtidig.** Taket er 12 (`MAKS_OKTER`).

Alt dette dekkes av TEST-punktet i etappe 2, unntatt det siste.

## 3. Feil prøvene fant, rettet før drift

- Øktene kunne lese designene når mappen `data/` sto åpen på verten. I
  drift var den stengt. Tjeneren stenger den nå selv.
- Deloppgaven til Plate ble ført som en egen samtale, og forbruket delt.
- Åpnet kunden et annet prosjekt i en ny fane, kunne agenten i den gamle
  fanen ha endret det nye. Den gamle samtalen avsluttes nå.

Nærmere om hver: `docs/erfaringsoverforing.md`, C1, C4 og C5.

## 4. Valg chat 2 tok, som kan gjøres om

| Valg | Hvorfor |
|---|---|
| Forslagene på en gren fra etappe 1 er beholdt, under «Forslag», med løkka i `hugr.rs` | Bygget og prøvd. Chat 1 heller mot det samme, og Jørn har ikke avgjort det. |
| Claude Sonnet 5.5 hos alle unntatt Kontroll, som har GPT-6.1 Sol | Den som lager, kontrollerer ikke. Kunden kan ikke velge modell. |
| Modusen Sammenstilling heter «Samling» på knappen | Plassen. |
| Økten starter når kunden åpner et prosjekt med samtalen synlig, ikke ved innlogging, og stopper fem minutter etter at siste fane er lukket | En økt bruker rundt 600 MB. |

## 5. Åpent hos Jørn

1. **TEST-punktet i etappe 2** (HANDOVER.md).
2. **Kostnad per samtale.** Rammen per firma per måned er uendret
   (5 000 000 tokens). Grensen på 200 000 tokens per jobb gjelder bare
   «Forslag». I en samtale spør Zoo Code kunden etter 60 kall, men det er
   ingen grense i tokens. Trengs det en?
3. **Forslagene på en gren:** beholdes, eller tas ut?
4. **Hvor lenge samtalene beholdes**, og hva som skjer når en kontakt
   fjernes. I dag slettes de bare av kontakten selv.
5. **Peker til `blogeditor`** om at en innlogget bruker kan lese filer
   gjennom code-server (handover 1 → 2, kapittel 3.3). Ikke sendt.

## 6. Verdt å vite

- **Tilbake til etappe 1:** `docker tag cadifai-solidcraft:etappe1
  cadifai-solidcraft:latest && docker compose up -d --no-build`.
  Databasen fikk bare tillegg. Tilbakerullingen er ikke prøvd.
- **Backup fra før drift:** `~/cadifai-solidcraft-backup/`, prosjektene og
  `foer-etappe2-cadifai_solidcraft-2026-12-29.dump.age`. Dumpen slettes
  ikke av seg selv.
- **Kan slettes på verten:** imaget `cadifai-okt-prove:latest`, `/tmp/sc`,
  `/tmp/knekk` og `/tmp/okt`.
- **Prøveoppsettet bruker aldri vertsnett:** containeren har `NET_ADMIN`,
  og på vertsnettet ville reglene blitt satt i brannmuren til raven.

Ingenting er endret i andre repoer.
