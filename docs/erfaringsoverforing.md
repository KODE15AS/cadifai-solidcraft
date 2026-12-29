# Erfaringsoverføring: det Cadifai har lagt rundt Zoo Code

Cadifai 3D-CAD kjører **Zoo Code 3.98.3** i **code-server 4.140.0**, de
samme utgavene som `blogeditor`. Begge er pinnet i `Dockerfile`. Zoo Code
er ikke endret i kilden: alt ligger rundt den, som innstillinger, en egen
utvidelse, MCP-tjenere og noen få endringer i de bygde filene.

Dokumentet er lista over tilpasningene, med hva hver av dem trenger av Zoo
Code og hvordan den prøves. Nye tilpasninger føres inn i samme commit som
koden.

E-numrene er de samme som i `blogeditor/docs/erfaringsoverforing.md`, så en
rettelse i den ene kan føres over til den andre. Her står det som er
annerledes. C-numrene finnes bare hos Cadifai.

## Slik oppgraderer du

1. Bytt **én** ting om gangen i `Dockerfile`: Zoo Code (`ZOO_VERSJON` og
   `ZOO_SHA256`), code-server eller SolidCraft.
2. `docker build -t cadifai-solidcraft:prove .` Bygget stopper når en tekst
   `hugr/blankt-ui.py` treffer, er endret, eller et navn i
   `hugr/zoo-krav.py` er borte. Meldingen sier hvilket nummer det gjelder.
3. `test/kjor.sh`. Et grønt bygg viser bare at navnene finnes. Prøvene
   viser at det virker.
4. Er SolidCraft byttet: gå gjennom listene i `tjener/src/verktoy.rs`.
   Tjeneren starter ikke hvis en kommando i tillatt-lista er borte. Nye
   kommandoer i en familie som er sluppet til, blir åpne av seg selv.

## Tilpasningene

| Nr. | Hva | Hos Cadifai |
|---|---|---|
| E1 | Det blanke UI-et | `hugr/blankt-ui.py`, uten KODE15-profilen. Panelet i code-server er også skjult. |
| E2 | Lageret og fila med innstillingene | Ett lager per kontakt: `/samtaler/<firma>/<kontakt>`. Fila skrives når økten starter, og endres ikke mens den går. |
| E3, E4 | Bare MCP godkjennes, ingen kommandoer | Som i Blogeditor (`tjener/src/okt.rs`). Terminalen er også stengt for kunden: profilen peker på `nologin`, og tastene er tatt bort. Grensen er C1. |
| E5 | Tak | 60 kall uten å spørre kunden (`tak_kall` i `hugr/agenter.json`). Taket i kroner er per firma per måned (C2). |
| E6 | Det som er slått av | Som i Blogeditor. |
| E7 | Modellprofilene | Én per agent. `openAiBaseUrl` har merket til økten (C2). Nøkkelen i profilen er en tekst uten verdi. |
| E8 | Agentene som moduser | Åtte agenter, alle med bare gruppen `mcp`. De innebygde er skrevet over med tomme. |
| E9 | MCP-tjenerne | `cadifai` (endrer), `cadifai-les` og `cadifai-eksport`. Se C3. |
| E10 | Reglene | `hugr/regler/`, og SolidCrafts egne veiledninger, som hentes fra den pinnede CLI-en når imaget bygges. |
| E11 | Samtalen som hele flaten | Som i Blogeditor. |
| E12, E13 | API-et og innsiden av Zoo Code | Som i Blogeditor, og `clearTask` (C4). |
| E14 | Samtalene på disk | `tjener/src/samtaler.rs`. En samtale er roten med alle deloppgavene (C5). |
| E15 | Arbeider bare mens et vindu er åpent | Gjelder også her. Skjuler kunden samtalen, blir rammen stående, så agenten arbeider videre. |
| E16 | Last opp fil | Finnes ikke. |
| E17 | Kall fra andre sider | Fra etappe 1 (`Origin` må være tjenestens egen). |
| E19 | Fargene | Cadify web-profil: `#F05025`, `#3E4958`, `#00102E`, `#DBDBDB` og `#F4F5F7`. Endres `flate/public/cadify.css`, må de endres i `okt.rs` også. |
| E20 | Fokus blir i editoren | `flate/src/lib/Samtale.svelte`. |
| E21 | Agentknappene | Dirigent er valgt fra start. Et trykk velger bare, og Enter sender. Spør Plate om noe i en samtale som startet hos Dirigent, svarer Enter i den samme samtalen. |
| E22 | E-post | Finnes ikke. |

### C1 Hver kontakt er sin egen systembruker

Code-server svarer på `GET /ide/vscode-remote-resource?path=…` med enhver
fil brukeren den kjører som, kan lese. Skillet mellom kundene kan derfor
ikke ligge i Zoo Code. Det ligger i Linux:

- `tjener/src/forelder.rs` beholder root og kan bare starte og stoppe
  code-serveren til en kontakt. Tjeneren går som bruker 1000, øktene som
  20000 til 29999. Nummeret er fast (`kontakt_bruker` i databasen) og gis
  aldri til noen andre.
- Code-serveren lytter på en sokkel i en mappe bare kontakten og tjeneren
  når. Tjeneren sjekker at det er kontakten selv som lytter.
- `nftables` slipper øktbrukerne bare til tjeneren på `127.0.0.1`.
- `/data` settes til 700 av tjeneren ved oppstart. Skilleprøven fant
  29.12.2026 at designene ellers var lesbare for øktene når mappen på
  verten sto åpen. I drift sto den på 700.

Det alle i containeren kan lese, kan også en kunde lese: reglene til
agentene, `agenter.json` og programfilene. Det skal aldri ligge noe
hemmelig der.

**Prøves med:** `test/kjor.sh skille`.

### C2 Merket til økten, og veien til Opper

Adressene Zoo Code får, har et tilfeldig merke
(`/intern/opper/<merke>`, `/mcp/<merke>/<tjener>`). Det sier hvem kallet
gjelder. `tjener/src/proxy.rs` legger på nøkkelen, slipper bare modellene i
fasiten, og leser forbruket av strømmen. Raden i `forbruk` skrives også når
kunden avbryter. Er månedens ramme brukt opp, er svaret 403: Zoo Code prøver
429 på nytt i det uendelige.

**Prøves med:** `test/kjor.sh samtale`.

### C3 Hva en agent kan gjøre med SolidCraft

Verktøyene har samme navn og argumenter som i SolidCrafts egen MCP-tjener,
fordi veiledningene bruker dem. `tjener/src/verktoy.rs` avgjør hva som
slipper til: en tillatt-liste over familier, en liste over unntak, og en
egen liste for dem som bare leser. `execute` og `call_command` finnes hos
alle, men hos `cadifai-les` og `cadifai-eksport` tar de bare kommandoer som
leser. Argumenter som peker på en fil eller en adresse, avvises.

Kallet utføres i den åpne fanen (`bro.rs`, `flate/src/lib/bro.ts`). Et kall
kan gi flere steg i angrehistorikken til SolidCraft. «Angre agentens siste
endring» og verktøyet `undo` tar hele kallet.

**Prøves med:** `cargo test`, og `test/kjor.sh samtale`.

### C4 Et vindu som er avløst, slipper samtalen

Verktøyene går til fanen kunden brukte sist, og den kan vise et annet
prosjekt enn det agenten arbeider i. To ting hindrer at feil design endres:

- Samtalen hører til ett prosjekt, og verktøyene nekter når fanen viser et
  annet (`samtaler::passer`). Vet ikke tjeneren hvilken samtale som er
  åpen, nekter den også.
- Åpner kunden en ny fane, avslutter utvidelsen i den gamle samtalen der
  (`slippSamtalen`). Den ligger i historikken. Det samme skjer med vinduet
  som henger igjen etter en omlasting.

**Prøves med:** `test/kjor.sh samtale` («et annet prosjekt i en ny fane»).

### C5 Roten til en deloppgave

Zoo Code oppgir ikke alltid roten på oppgaven som står i ruten. Uten roten
ble Plates deloppgave ført som en egen samtale uten tittel, og forbruket
delt på to. Både utvidelsen (`rotTil`) og tjeneren (`rot_i`) følger derfor
foreldrene i `history_item.json`.

**Prøves med:** `test/kjor.sh samtale` («samtalen står i lista»).

## Det som er prøvd, og når

| Dato | Zoo Code | Prøvd | Ikke prøvd |
|---|---|---|---|
| 29.12.2026 | 3.98.3 | `test/kjor.sh` mot imaget som gikk i drift: 26 prøver av API-et, 16 av flaten, 15 av samtalen og 40 kontroller av skillet. Begge modellene svarte på et kall med verktøy og strøm rett mot Opper, med forbruk i strømmen. | En hel samtale med ekte modeller: prøvene bruker en falsk Opper med fast manus. Om agentene følger reglene (E10), velger riktig kommando og spør når de skal, er derfor ikke vist. Samtalen gjennom den offentlige adressen med innlogging i Kontakter. Flere enn tre økter samtidig. |
