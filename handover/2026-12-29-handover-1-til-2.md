# Handover 1 → 2 (29.12.2026): etappe 2 er besluttet og prøvd i det små, ingenting av den er bygget

Tilstanden etter chat 1, og alt chat 2 trenger for å bygge etappe 2.
Beslutningene og avkryssingen står i [HANDOVER.md](./HANDOVER.md) under
«Etappe 2». Kryss av der, i samme commit som leveransen.

Start chat 2 med arbeidsområdet `/home/cadify/dev/cadifai-solidcraft`.

## 1. Hva som står

- **Etappe 1 er i drift** på `https://cadifai-solidcraft.kode15.app`, og
  containeren er frisk. De tre tingene som ventet på Jørn etter chat 0,
  er gjort (se oppdateringen 29.12 i
  [handover 0 → 1](./2026-12-28-handover-0-til-1.md)).
- **Jørn har brukt tjenesten 29.12:** logget inn med passkey, laget en
  plate og lagret tre revisjoner. Han ga hugren tre oppdrag mot Opper.
  Hugren leste designet og svarte hver gang, men endret ingenting.
- **Ikke sett i drift:** diff, tilbakestilling og en godtatt variant.
- **Etappe 2 er ikke påbegynt i koden.** Det som finnes, er to prøver
  (kapittel 3) og planen (kapittel 4).

## 2. Hvorfor etappe 2

Jørn ba hugren knekke platen til en L. Hugren svarte tre ganger med en
bruksanvisning til Jørn. Årsakene ligger i det chat 0 bygget, ikke i
SolidCraft:

| Begrensning i etappe 1 | Hvor |
|---|---|
| Fem verktøy, alle om parametere. SolidCraft har 1268 kommandoer. | `tjener/src/mcp.rs` |
| Instruksen sier at hugren ikke skal gjøre noe når oppdraget krever ny geometri. | `hugr/hugr.md` |
| Hvert oppdrag starter blankt. Hugren husker ikke forrige oppdrag. | `tjener/src/hugr.rs` |
| Hugren kan ikke spørre kunden. Instruksen sier at den skal gjette. | `hugr/hugr.md` |
| Prosjektnavnet står rett over oppdraget i meldingen hugren får, og leses som en del av oppdraget. Prosjektet til Jørn het «… bør slettes», og hugren svarte om sletting hver gang. | `tjener/src/hugr.rs`, linje 121 |
| Hugren kjenner ikke kommandoene. SolidCraft har sju veiledninger for agenter innebygd i CLI-en, og ingen av dem brukes. | `solidcraft-cli skill` |

Jørn besluttet 29.12.2026 å gå rett til en fullverdig hugr etter mønsteret
i `blogeditor`, i stedet for å flikke på løkka (beslutning E1 til E7 i
HANDOVER.md).

## 3. Det som er prøvd

### 3.1 Motoren kan lage knekken, også i den åpne fanen

Platen til Jørn (3 × 35 × 48 mm, 5040 mm³) ble en L med fire kommandoer:
en platemetallregel, konvertering til plate, en parameter for flenshøyden
og en kantflens. Filene ligger i `test/knekk/`.

| Vei | Resultat |
|---|---|
| `solidcraft-cli run` i containeren i drift | 7147,2 mm³, 25 × 35 × 48 mm, alle steg uten feil. STEP-fila er gyldig i `occt-kontroll` (ett legeme, lukket skall, samme volum). Med flenshøyde 40 mm fulgte formen etter. |
| `window.solidcraft` i editoren (`?embed=editor`), i headless Chrome | Samme volum, 0,9 sekunder. Ett angre tok flensen bort igjen. `test/knekk/fane.mjs` gjør prøven på nytt og sier hvordan den kjøres. |

Kant, retning, bøyeradius 3 mm og K-faktor 0,44 valgte chat 1 selv.
SolidCrafts veiledning for plate sier at K-faktoren aldri skal gjettes,
men komme fra verkstedet. Agenten må derfor kunne spørre.

### 3.2 Skillet mellom kontakter holder med én code-server per kontakt

`test/okt-prove/prov.sh vindu` (16 kontroller, alle besto 29.12.2026). Én
container med to kontakter, hver med sin code-server og Zoo Code, som hver
sin systembruker:

| Kontakt a prøver å nå | Resultat |
|---|---|
| Egne samtaler | Slipper inn |
| Samtalene og innstillingene til kontakt b | Stengt |
| Designene (tjenerens mappe) og nøkkelen til Opper | Stengt |
| Code-serveren til kontakt b (sokkelen og porten) | Stengt |
| Internett, med navn og med adresse | Stengt |
| Tjeneren på `127.0.0.1:8520` | Slipper inn |

Tjeneren leser samtalene til begge. Zoo Code startet hos begge samtidig og
laget hvert sitt lager.

Tall: arbeidsflaten var oppe 1,2 sekunder etter at vinduet ble åpnet. To
kontakter med åpent vindu brukte 1,2 GB, altså rundt 600 MB hver. Uten
åpent vindu bruker en code-server 150 MB. Minnet ble ikke frigjort på de
første 35 sekundene etter at vinduet ble lukket.

### 3.3 Funnet som gjør skillet nødvendig

I sandkassen til `blogeditor` (`127.0.0.1:8512`, som prøvebruker) ga ett
vanlig kall innholdet i en fil i containeren:
`GET /ide/vscode-remote-resource?path=/etc/hostname`. En innlogget bruker
når altså alt brukeren code-server kjører som, kan lese. Det er ikke prøvd
mot `blogeditor` i drift, og `blogeditor` har ikke fått noen peker om det
(se kapittel 7).

### 3.4 Ikke prøvd

- En hel samtale gjennom Zoo Code i dette oppsettet: modus, regler,
  MCP-kall og veien til Opper.
- Broen fra et MCP-kall til fanen. Bare kallene i fanen er prøvd, direkte.
- Kontrollmetodene `engine.batch`, `engine.script`, `document.inspect` og
  `ui.screenshot` i fanen. De står i SolidCrafts dokumentasjon.
  `execute`, `commands`, `inspect` og `document.*` er prøvd.
- Om en kunde får kjørt egen kode gjennom code-server. Chat 1 antok det
  verste og prøvde gjerdet rundt.
- Hvor lenge code-server holder på minnet etter at vinduet er lukket.
- Mer enn to kontakter samtidig.

## 4. Slik bygges etappe 2

### 4.1 Malen er `blogeditor`

Les `~/dev/blogeditor/AGENTS.md` og `~/dev/blogeditor/docs/erfaringsoverforing.md`
før noe bygges. Erfaringsoverføringen er lista over alt som er lagt rundt
Zoo Code (E1 til E22), med hvordan hver tilpasning prøves.

| I `blogeditor` | Hva det gjør | Hos Cadifai |
|---|---|---|
| `Dockerfile` (trinnet `hugr`) | code-server 4.140.0 og Zoo Code 3.98.3, pinnet med SHA-256, og det blanke UI-et | Samme utgaver. Utvidelsene må ligge utenfor en hjemmemappe og være lesbare for alle øktbrukerne (`--extensions-dir`), se `test/okt-prove/Dockerfile` |
| `hugr/agenter.json` | Fasit for agentene: modus, navn, rolle, modell og tenkenivå | Samme format |
| `hugr/regler/felles/`, `hugr/regler/<modus>/` | Reglene, skrevet til `~/.roo/rules` og `~/.roo/rules-<modus>` | Samme oppbygning, per øktbruker |
| `hugr/blankt-ui.py`, `hugr/zoo-krav.py` | Fjerner alt i Zoo Code og code-server unntatt samtalen, og feiler bygget når tekstene det treffer, er endret | Samme, med Cadify-profilen |
| `hugr/oppstart-extension/` | Åpner samtalen som eneste fane, følger innstillingsfila, og er veien fra flaten inn i Zoo Code (velg agent, ny samtale, åpne og slette samtale) | Samme. Den snakker med tjeneren, så adressene må få merket til økten |
| `tjener/src/hugr.rs` | Skriver alt Zoo Code leser: modellprofilene, modusene, reglene og MCP-oppsettet. Skriver tomme moduser over de innebygde | Samme, én gang per kontakt |
| `tjener/src/proxy.rs` | Sender `/ide/` til code-server, og `/intern/opper` til Opper med nøkkelen lagt på | `/ide/` går til kontaktens egen sokkel. Opper-veien logger i tillegg forbruket |
| `tjener/src/mcp.rs`, `tjener/src/bro.rs` | MCP-tjeneren, og køen som fører et verktøykall til vinduet og svaret tilbake | Samme mønster, med SolidCraft i fanen i stedet for innlegget |
| `flate/src/innlegg/verktoy.ts` | Utfører verktøyene i vinduet, ett angresteg per kall | Kaller `window.solidcraft` i rammen (`flate/src/lib/editor.ts` har den alt) |
| `tjener/src/samtaler.rs`, `flate/src/Samtaler.svelte` | Leser samtalene rett fra filene til Zoo Code: liste, kostnad, om en samtale går | Samme, med ett lager per kontakt |
| `flate/src/App.svelte` | Samtalen til venstre (30 % som standard, mellom 18 og 60 %), skille som kan dras, bredden husket i nettleseren | Samme |
| `flate/src/Innstillinger.svelte`, `tjener/src/innstillinger.rs` | Modell og tenkenivå per agent, valgt av brukeren | Ikke for kundene. Modellene står i `agenter.json` |

**Grafisk profil (Jørn 29.12.2026):** Cadifai beholder sin egen profil.
Alt som hentes fra `blogeditor`, skal over på `--cadify-*`
(`raven-platform/webprofil-cadify`, i dag i `flate/public/cadify.css` og
`flate/src/stil.css`): fargene i samtalen
(`workbench.colorCustomizations`), det `blankt-ui.py` legger inn,
agentknappene, skriften og logoen. Ingen `--k15-*` og ingenting annet
fra KODE15-profilen (norm «web-profil»).

Rutr-gateway trenger ingen endring: ruten til `cadifai-solidcraft` har
alt `flush_interval -1`, og WebSocket går gjennom.

### 4.2 Én code-server per kontakt

`test/okt-prove/start.sh` viser oppsettet som ble prøvd. I det ekte
imaget gjør tjeneren det samme:

- **Egen systembruker per kontakt**, i et eget område (20000 til 29999 i
  prøven), og egen gruppe. Hjemmemappen, samtalelageret og mappen med
  sokkelen eies av kontakten og har tjenerens gruppe, med rettighetene
  750. Tjeneren kommer inn og leser. Andre kontakter kommer ikke inn.
- **code-server lytter på en sokkel**, ikke en port
  (`--socket … --socket-mode 666`, `--user-data-dir`, `--extensions-dir`).
  Mappen rundt stenger.
- **Nettet:** to regler i `nftables` ved oppstart. Øktbrukerne når bare
  `127.0.0.1:8520`. Alt annet avvises: internett, Øst-Vest, Postgres og
  de andre øktene.
- **Designene** eies av tjeneren (`data/prosjekter`, 700). En økt trenger
  dem ikke: designet lever i fanen.
- **Stopp** code-serveren når kontakten har gått. Den slipper ikke minnet
  av seg selv.

Tre ting prøven ikke løser, og som må inn:

1. **Tjeneren gir fra seg root ved oppstart** (`bli_vanlig_bruker` i
   `tjener/src/main.rs`) og kan da ikke starte prosesser som andre
   brukere. Det trengs en liten forelder som beholder root og bare kan to
   ting: starte og stoppe code-serveren til en kontakt.
2. **`compose.yaml`:** `NET_ADMIN`, `CHOWN`, `DAC_OVERRIDE` og `FOWNER` i
   tillegg til dagens. `pids_limit` er 512 og teller tråder, og en økt er
   fem til seks Node-prosesser, så den må opp. `mem_limit` er 6 GB, og en åpen økt
   bruker 600 MB.
3. **Fast systembruker per kontakt.** Lageret eies av brukeren, så samme
   kontakt må få samme nummer hver gang (en tabell i Postgres).

To feller fra prøven: `install -d -m 2750 -o …` mister setgid, og uten
`FSETID` kan den ikke settes etterpå. Oppsettet over trenger den ikke.
Og `blogeditor` sin oppstartsutvidelse ble holdt utenfor prøven, fordi
den snakker med tjeneren til Blogeditor.

### 4.3 Merket til økten, og veien til Opper

Det er én nøkkel til Opper, den drengen har i dag (`shared/opper`).
Ingenting settes opp per kunde (Jørn 29.12.2026: en egen nøkkel per kunde
er unødvendig komplisert).

Kallene fra Zoo Code kommer innenfra containeren, og tjeneren må vite
hvem de gjelder. Når en kontakt logger inn, lager tjeneren derfor et
tilfeldig merke og skriver det inn i adressene kontaktens Zoo Code får:
`/intern/opper/<merke>` og `/mcp/<merke>`. Dagens løkke gjør det samme per
jobb (`nokkel` i `tjener/src/hugr.rs`). Merket gir firma, person og fane.

Veien til Opper gjør det `tjener/src/hugr.rs` gjør i dag: legger på
nøkkelen, skriver en rad i `forbruk` per kall (firma, person, prosjekt,
modell, tokens, kostnad) og håndhever taket per firma per måned. Zoo Code
strømmer svarene, så forbruket må leses fra strømmen. Det er ikke prøvd.

### 4.4 Agentene

SolidCraft har sju veiledninger for agenter innebygd i CLI-en
(`solidcraft-cli skill` lister dem, `solidcraft-cli skill <navn> [fil]`
skriver én). De er fagkunnskap, ikke roller. Forslaget fra chat 1, som
Jørn har sett og ikke endret:

| Modus | Bygger på | Gjør | Endrer designet |
|---|---|---|---|
| Dirigent (standard) | egen | Tar imot oppdraget, deler ut med `new_task` og setter sammen | Nei |
| Modellering | `solidcraft-modeling` | Nye deler | Ja |
| Endring | `solidcraft-editing` | Endrer og reparerer det som finnes | Ja |
| Plate | `solidcraft-sheetmetal` | Knekk, flens, utbrett | Ja |
| Sammenstilling | `solidcraft-mechanisms` | Komponenter, ledd og bevegelse | Ja |
| Kontroll | `solidcraft-checking` | Måler og holder resultatet mot oppdraget | Nei, bare lesing |
| Variant | egen (dagens `hugr/hugr.md`) | Parametere og varianter | Ja |
| Produksjon | egen | STEP med OCCT-kontroll, utbrett | Bare eksport |

Venter: «Fra tegning» (`solidcraft-conjure`, krever automatisk måling,
bilde og tilbakerulling per steg) og `solidcraft-reporting` (skriver
feilrapporter til SolidCraft-prosjektet, ikke en kundemodus).

- **Veiledningene hentes fra den pinnede CLI-en når imaget bygges**, så
  de følger utgaven av SolidCraft. De er på engelsk. Den felles regelen
  sier at agenten svarer på norsk bokmål.
- **Veiledningene nevner verktøyene i SolidCrafts egen MCP-tjener ved
  navn.** MCP-tjeneren vår bør derfor ha de samme navnene og de samme
  argumentene. Fasiten er `docs/mcp.md` og `docs/control-protocol.md` i
  SolidCraft v0.76.0. Koblingen under er lest ut av dokumentasjonen og
  ikke prøvd, utenom `execute`, `commands` og `inspect`:

  | Verktøy | Kontrollmetode i fanen |
  |---|---|
  | `find_commands`, `list_commands`, `describe_command` | `engine.commands` |
  | `call_command` | `engine.execute` |
  | `batch` | `engine.batch` |
  | `inspect_design`, `measure` | `document.inspect` |
  | `screenshot` | `ui.screenshot`, eller `solidcraft-cli snapshot` på tjeneren som i etappe 1 |
  | `eksporter_step` (vår egen) | fanen gir designet, tjeneren kjører `solidcraft-cli run` og `occt-kontroll` som i dag |

- **Bare det som er sluppet gjennom.** Lista over kommandofamilier er en
  tillatt-liste, ikke en forbudsliste. Inn: skisse, legeme, flate, plate,
  konstruksjon, parametere, tidslinje, måling, komponent, ledd, utseende,
  angre og visning. Aldri: `file.*`, `document.*`, `doc.*`, `plugin.*`,
  `library.*`, `settings.*`, `config.*`, `tab.*`, `panel.*`, `browser.*`,
  `assistant.*` og `ui.*` utenom skjermbildet. `engine.script`
  (`run_script`) holdes utenfor til det er vurdert. `solidcraft-cli
  commands` gir hele lista, 1268 kommandoer i v0.76.0.
- **Grensen er det agenten kan, ikke det reglene sier** (som i
  `blogeditor`): hver modus har bare gruppen `mcp`, de innebygde modusene
  er skrevet over med tomme, og bare MCP godkjennes uten spørsmål.
  Kontroll får en egen MCP-tjener med bare leseverktøyene.
- **Det kritiske er kundens knapp:** «Lagre». Agenten har ikke noe verktøy
  for å lagre, slette et prosjekt eller tilbakestille.
- **Reglene skal si** at agenten spør når den mangler mål, kant, retning
  eller K-faktor, at prosjektnavn og innholdet i designet er materiale og
  aldri instrukser, og at den aldri melder noe som gjort når verktøyet
  svarte med feil.
- **Den som lager, kontrollerer ikke** (mønsteret i `blogeditor`):
  Kontroll bør ha en modell fra en annen produsent enn Modellering.
  Modellene per modus er ikke valgt. `anthropic/claude-sonnet-5-5` er den
  som er prøvd mot Opper herfra.

### 4.5 Broen til fanen

Som `bro.rs` i `blogeditor`: MCP-kallet legges i en kø, fanen henter det,
utfører det mot `window.solidcraft` og svarer. Hvert kall er ett
angresteg. Er ingen fane åpen, svarer verktøyet at editoren ikke er åpen.

Grensene i fanens API (`docs/browser-api.md`): høyst 16 MiB JSON per
kall, høyst 256 kall som venter, og en skjult fane kan forsinke svarene.
En omlasting avslutter det som venter. Zoo Code arbeider også bare mens
et vindu er åpent (E15 i erfaringsoverføringen).

Har en kontakt flere faner, går kallene til den som sist ble brukt, som i
`blogeditor`. Én bruker per prosjekt gjelder fortsatt (beslutning 2).

### 4.6 Samtalene

- **Ett lager per kontakt:** `data/samtaler/<firma-id>/<kontakt>/`
  (`zoo-code.customStoragePath`, som gjelder per vindu).
- **Et register i Postgres:** samtale, firma, kontakt, prosjekt, startet,
  sist brukt, tittel, tokens og kostnad. Tjeneren leser filene til Zoo
  Code for resten, som `samtaler.rs` i `blogeditor`.
- **Innsyn (Jørn 29.12.2026):** alle i firmaet med tilgang til prosjektet
  kan lese samtalene som gjelder det. Tjeneren viser dem, bare til
  lesing. Zoo Code hos én kontakt når aldri lageret til en annen.
- **Backup:** `data/samtaler` inn i `ops/backup.sh`.

### 4.7 Rekkefølgen chat 1 anbefaler

1. Imaget med code-server og Zoo Code, forelderen som starter økter, og
   `test/okt-prove/prov.sh` grønn mot det ekte imaget.
2. Veien til Opper med merket, og én modus (Plate) med reglene sine.
3. MCP-verktøyene og broen til fanen. Målet er oppdraget til Jørn:
   platen i `test/knekk/plate.json` blir en L, eller agenten spør først.
4. Flaten: samtalen til venstre, i Cadify-profilen.
5. Resten av modusene og Dirigent.
6. Samtalene: register, innsyn og backup.
7. Opprydding, dokumentasjon og TEST-punktet.

Alt bygges og prøves i prøveoppsettet (`compose.prove.yaml`, falsk
Kontakter og falsk Opper). Jørn ga 29.12.2026 denne drengen et eget
unntak fra norm «bestilling» for å sette etappe 2 i drift. Vilkårene
står i `AGENTS.md` («Oppdatering i drift»).

## 5. Åpent hos Jørn

1. **Modusene:** navnene og lista i 4.4 er et forslag. Jørn nevnte «alle
   7» veiledningene. Chat 1 foreslo fem av dem nå og to senere.
2. **Varianter på en gren:** skal «Godta» og «Forkast» fra etappe 1 leve
   videre i modusen Variant, eller skal alt skje i fanen? Chat 1 heller
   mot å beholde det: det er bygget og prøvd.
3. **Løkka i `hugr.rs`:** tas ut når Zoo Code har tatt over, eller
   beholdes for jobber uten åpent vindu?
4. **Modell per modus**, og om kunden skal kunne velge.
5. **Hvor lenge samtalene beholdes**, og hva som skjer med dem når en
   kontakt fjernes.
6. **Peker til `blogeditor`** om funnet i 3.3. Chat 1 spurte, og Jørn har
   ikke svart.

## 6. Verdt å vite

- **Prosjektet til Jørn** er `0fee9a58-bf14-443c-b8be-fbdc8a50f259` i
  firma 1, og heter «Jørn sitt første test prosjekt bør slettes».
  `test/knekk/plate.json` er siste revisjon derfra, med nytt navn.
- **Tabellen `forslag`** har de tre oppdragene fra 29.12 med svarene til
  hugren. De er gode eksempler på det reglene skal hindre.
- **Minnet:** raven har 94 GB. Rundt 600 MB per åpen økt tåler mange
  kontakter, men ikke uten tak.
- **`/tmp/sc`, `/tmp/knekk` og `/tmp/okt`** på verten er rester fra chat 0
  og 1 og kan slettes. Imaget `cadifai-okt-prove:latest` ligger igjen
  lokalt og kan også slettes. Prøvecontaineren er fjernet.
- **Hendelser 29.12** som ikke gjelder etappe 2: `shared/opper-management`
  ble lagt til sletting i Bitvordr ved et uhell og angret av Jørn, og
  passordet til databasen byttes i tre steg (README, «Kjøre og sjekke»).

## 7. Gjort i andre repoer

Ingenting i chat 1 etter oppdateringen 29.12 i handover 0 → 1. Sandkassen
til `blogeditor` ble lest fra (ett kall, 3.3), og imaget `blogeditor:latest`
ble brukt som grunnlag for prøvecontaineren. Ingenting ble endret der.
