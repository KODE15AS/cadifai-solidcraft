# Cadifai SolidCraft: én container (norm «container») med flaten,
# tjeneren, SolidCraft for nettleseren (WASM-pakken) og for tjeneren
# (`solidcraft-cli`), og OpenCascade-kontrollen av STEP-filer.
#
# Samtalen med hugren går i code-server med Zoo Code, én per innlogget
# kontakt og hver som sin egen systembruker (tjener/src/okt.rs).
#
# Imaget har verken Docker-klient, nøkler til GitHub eller nettleser.
# Hugren når bare MCP-verktøyene i tjeneren.
#
# Det blanke UI-et (hugr/blankt-ui.py) treffer eksakte tekster i Zoo Code
# og code-server, og bygget feiler når en av dem ikke treffer. Oppgrader
# derfor én ting om gangen (docs/erfaringsoverforing.md).

# --- SolidCraft, pinnet (beslutning 11) --------------------------------------
# Web og CLI hentes fra samme release og sjekkes mot SHA256SUMS.txt i
# releasen. Oppgradering: bytt versjon og begge summene i samme commit,
# og kjør prøvene (test/kjor.sh) før drift. Aldri nightly.
FROM debian:trixie-slim AS solidcraft
ARG SOLIDCRAFT_VERSJON=0.76.0
ARG SOLIDCRAFT_WEB_SHA256=4d02c917cdf1430796bbe2dbbce30f17b76bb747c670b45b3ccfd0c1c73de847
ARG SOLIDCRAFT_CLI_SHA256=223e920db124747d6df5f3317d051c2f8ee2fe21f37e1873889454be6d26019b
# 9 gir 82 MB på 41 s, 11 gir 70 MB på sju minutter (målt 28.12.2026,
# WASM-fila er 300 MB ukomprimert). Kunden laster pakken ned én gang per
# utgave, og laget bygges bare på nytt når utgaven byttes.
ARG BROTLI_KVALITET=11
RUN apt-get update \
  && apt-get install -y --no-install-recommends ca-certificates curl unzip brotli \
  && rm -rf /var/lib/apt/lists/*
WORKDIR /hent
RUN base="https://github.com/tangency-labs/solidcraft/releases/download/v${SOLIDCRAFT_VERSJON}" \
  && curl -fsSL -o web.zip "${base}/solidcraft-web-${SOLIDCRAFT_VERSJON}.zip" \
  && curl -fsSL -o cli.tar.gz "${base}/solidcraft-cli-${SOLIDCRAFT_VERSJON}-linux-x86_64.tar.gz" \
  && echo "${SOLIDCRAFT_WEB_SHA256}  web.zip" | sha256sum -c - \
  && echo "${SOLIDCRAFT_CLI_SHA256}  cli.tar.gz" | sha256sum -c - \
  && unzip -q web.zip \
  && tar xzf cli.tar.gz \
  && mkdir -p /opt/solidcraft \
  && mv "solidcraft-web-${SOLIDCRAFT_VERSJON}" /opt/solidcraft/web \
  && mv "solidcraft-cli-${SOLIDCRAFT_VERSJON}-linux-x86_64" /opt/solidcraft/cli \
  && rm web.zip cli.tar.gz
# `.br` ved siden av fila: tjeneren sender den når nettleseren tar Brotli
# (tower-http `precompressed_br`). Originalen blir liggende for dem som
# ikke gjør det.
RUN cd /opt/solidcraft/web \
  && find . -type f \( -name '*.wasm' -o -name '*.js' -o -name '*.css' -o -name '*.html' -o -name '*.svg' -o -name '*.txt' -o -name '*.json' -o -name '*.webmanifest' -o -name '*.ttf' -o -name '*.otf' \) -size +1k \
       -exec brotli -q "${BROTLI_KVALITET}" --lgwin=24 -k {} \; \
  && du -b ./*.wasm ./*.wasm.br | tee /opt/solidcraft/storrelse.txt

# --- Flaten (Svelte 5 + TypeScript) -------------------------------------------
FROM node:22-trixie-slim AS flate
WORKDIR /app
COPY flate/package.json flate/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY flate/ .
RUN npm run build

# --- Tjeneren (Rust) -----------------------------------------------------------
# Samme Debian-utgave som imaget den kjører i (glibc).
FROM rust:1-slim-trixie AS tjener
WORKDIR /app/tjener
COPY tjener/Cargo.toml tjener/Cargo.lock ./
COPY tjener/src src
# Instruksen til hugren bygges inn i programmet (tjener/src/hugr.rs).
COPY hugr /app/hugr
RUN cargo build --release --locked

# --- OpenCascade-kontrollen (beslutning 12) -----------------------------------
FROM debian:trixie-slim AS occt
RUN apt-get update \
  && apt-get install -y --no-install-recommends g++ \
       libocct-data-exchange-dev libocct-modeling-algorithms-dev libocct-modeling-data-dev libocct-foundation-dev \
  && rm -rf /var/lib/apt/lists/*
COPY occt/occt-kontroll.cpp /occt/
RUN g++ -O2 -std=c++17 -I/usr/include/opencascade -o /occt/occt-kontroll /occt/occt-kontroll.cpp \
      -lTKDESTEP -lTKXSBase -lTKShHealing -lTKTopAlgo -lTKGeomAlgo -lTKBRep -lTKGeomBase -lTKG3d -lTKG2d -lTKMath -lTKernel

# --- Utvidelsen som holder det blanke UI-et -------------------------------------
# code-server stoler på extensions.json og ser ikke en mappe som bare er
# kopiert inn. Utvidelsen pakkes derfor som vsix.
FROM node:22-trixie-slim AS utvidelse
WORKDIR /utv
COPY hugr/oppstart-extension/ .
RUN npx --yes @vscode/vsce@3 package --skip-license --allow-missing-repository -o /oppstart.vsix

# --- Hugren: code-server med Zoo Code og blankt UI ------------------------------
# De samme utgavene som Blogeditor, der tilpasningene er prøvd.
FROM codercom/code-server:4.140.0-debian AS hugr
ARG ZOO_VERSJON=3.98.3
ARG ZOO_SHA256=62493b216ca5a80cac7443d4b0854a9b585f945983d232b2a6172c067823e4cb
USER root
RUN apt-get update \
  && apt-get install -y --no-install-recommends ca-certificates curl python3 \
  && rm -rf /var/lib/apt/lists/*
COPY --from=utvidelse /oppstart.vsix /tmp/oppstart.vsix
# Utvidelsene deles av alle øktene: utenfor hjemmemappene, eid av root,
# og bare til lesing for øktbrukerne.
RUN curl -fsSL -o /tmp/zoo.vsix \
      "https://open-vsx.org/api/ZooCodeOrganization/zoo-code/${ZOO_VERSJON}/file/ZooCodeOrganization.zoo-code-${ZOO_VERSJON}.vsix" \
  && echo "${ZOO_SHA256}  /tmp/zoo.vsix" | sha256sum -c - \
  && install -d /opt/utvidelser \
  && code-server --extensions-dir /opt/utvidelser --install-extension /tmp/zoo.vsix \
  && code-server --extensions-dir /opt/utvidelser --install-extension /tmp/oppstart.vsix \
  && rm /tmp/zoo.vsix /tmp/oppstart.vsix
COPY hugr/blankt-ui.py hugr/zoo-krav.py hugr/agenter.json /opt/bygg/
RUN zoo="$(ls -d /opt/utvidelser/zoocodeorganization.zoo-code-${ZOO_VERSJON}*)" \
  && python3 /opt/bygg/zoo-krav.py "$zoo" \
  && python3 /opt/bygg/blankt-ui.py "$zoo" /usr/lib/code-server/lib/vscode/out/vs/code/browser/workbench/workbench.html /opt/zoo.json /opt/bygg/agenter.json \
  && chown -R root:root /opt/utvidelser && chmod -R a+rX,go-w /opt/utvidelser

# --- Cadifai SolidCraft ----------------------------------------------------------
FROM debian:trixie-slim
ARG SOLIDCRAFT_VERSJON=0.76.0
# git: prosjektrepoene. curl: helsesjekken. OCCT: bare det
# occt-kontroll lenker mot (ingen visualisering, ingen X). nftables:
# forelderen stenger nettet for øktbrukerne ved oppstart (forelder.rs).
# Hemmelighetene monteres under /hemmelig, som bare root kan åpne.
# Tjeneren leser dem som root og gir så fra seg root (main.rs).
RUN apt-get update \
  && apt-get install -y --no-install-recommends ca-certificates curl git brotli nftables \
       libocct-data-exchange-7.8 libocct-modeling-algorithms-7.8 libocct-modeling-data-7.8 libocct-foundation-7.8 \
  && rm -rf /var/lib/apt/lists/* \
  && groupadd -g 1000 cadifai && useradd -u 1000 -g 1000 -M -d /data -s /usr/sbin/nologin cadifai \
  && install -d -o cadifai -g cadifai /data \
  && install -d -m 700 -o root -g root /hemmelig \
  && install -d -m 711 -o root -g root /samtaler

COPY --from=solidcraft /opt/solidcraft/web /opt/solidcraft/web
COPY --from=solidcraft /opt/solidcraft/cli /opt/solidcraft/cli
COPY --from=solidcraft /opt/solidcraft/storrelse.txt /opt/solidcraft/storrelse.txt
COPY --from=occt /occt/occt-kontroll /usr/local/bin/occt-kontroll
COPY --from=tjener /app/tjener/target/release/cadifai-solidcraft /usr/local/bin/cadifai-solidcraft
COPY --from=flate /app/dist /opt/cadifai/flate
COPY --from=hugr /usr/lib/code-server /usr/lib/code-server
COPY --from=hugr /opt/utvidelser /opt/utvidelser
COPY --from=hugr /opt/zoo.json /opt/cadifai/zoo.json
COPY hugr/agenter.json /opt/cadifai/hugr/agenter.json
COPY hugr/regler /opt/cadifai/hugr/regler
RUN find /opt/cadifai/flate -type f \( -name '*.js' -o -name '*.css' -o -name '*.html' -o -name '*.svg' \) -size +1k -exec brotli -q 11 -k {} \; \
  && ln -s /usr/lib/code-server/bin/code-server /usr/local/bin/code-server \
  && code-server --version \
  && /opt/solidcraft/cli/solidcraft-cli --version \
  && occt-kontroll /dev/null >/dev/null

# Kommandokatalogen og veiledningene til agentene kommer fra den pinnede
# CLI-en, så de følger utgaven av SolidCraft.
RUN set -e; cli=/opt/solidcraft/cli/solidcraft-cli; r=/opt/cadifai/hugr/regler; \
  "$cli" commands --schemas > /opt/cadifai/hugr/kommandoer.json; \
  for par in modellering:modeling endring:editing plate:sheetmetal sammenstilling:mechanisms kontroll:checking; do \
    modus="${par%%:*}"; navn="solidcraft-${par##*:}"; \
    install -d "$r/$modus"; \
    "$cli" skill "$navn" > "$r/$modus/50-$navn.md"; \
    test -s "$r/$modus/50-$navn.md"; \
  done; \
  chmod -R a+rX /opt/cadifai

ENV PORT=8520 \
    DATA=/data \
    FLATE=/opt/cadifai/flate \
    SOLIDCRAFT_WEB=/opt/solidcraft/web \
    SOLIDCRAFT_CLI=/opt/solidcraft/cli/solidcraft-cli \
    SOLIDCRAFT_VERSJON=${SOLIDCRAFT_VERSJON} \
    OCCT_KONTROLL=/usr/local/bin/occt-kontroll \
    HUGR=/opt/cadifai/hugr \
    ZOO_FIL=/opt/cadifai/zoo.json \
    UTVIDELSER=/opt/utvidelser \
    SAMTALER=/samtaler \
    KJOR_SOM_UID=1000 \
    KJOR_SOM_GID=1000
EXPOSE 8520
# Starter som root for å lese /hemmelig og starte forelderen til øktene
# (forelder.rs), og går over til cadifai (1000) før noe annet skjer.
# init: true i compose gir PID 1 som rydder etter det tjeneren starter.
CMD ["cadifai-solidcraft"]
