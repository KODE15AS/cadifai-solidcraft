#!/usr/bin/env bash
# Prøvene til Cadifai SolidCraft, ende til ende mot imaget som går i drift:
#
#   api     test/api-prove.mjs    API-et, git, diff, bilder, hugr, STEP og OCCT
#   flate   test/flate-prove.mjs  flaten i headless Chrome, med editoren
#   samtale test/samtale-prove.mjs  en hel samtale med agentene, i Zoo Code
#   skille  test/okt-prove/prov.sh  skillet mellom kontaktene
#
# Bruk:  test/kjor.sh [api|flate|samtale|skille]      (uten valg: alle)
#
# Bygg imaget først: docker build -t cadifai-solidcraft:prove .
# Er alt grønt, er det det imaget som får navnet latest og går i drift
# (README, «Oppdatering»). Prøven starter sin egen
# container (compose.prove.yaml) med falsk Kontakter og falsk Opper og en
# database i minnet. Den rører ikke drift, og koster ingenting hos Opper.
set -uo pipefail
cd "$(dirname "$0")/.."

HVA="${1:-alle}"
PROVE=(docker compose -f compose.prove.yaml)
LOGG="${TMPDIR:-/tmp}/cadifai-solidcraft-prove"
mkdir -p "$LOGG"

stopp() {
  "${PROVE[@]}" down -v --remove-orphans >/dev/null 2>&1
}
trap stopp EXIT

start() {
  stopp
  if ! "${PROVE[@]}" up -d --wait >"$LOGG/compose.log" 2>&1; then
    tail -n 20 "$LOGG/compose.log"
    docker logs --tail 30 cadifai-solidcraft-prove 2>&1
    echo "Prøveoppsettet startet ikke."
    exit 1
  fi
}

[ -d test/node_modules ] || (cd test && npm ci --no-audit --no-fund >/dev/null)

rod=0
if [ "$HVA" = api ] || [ "$HVA" = alle ]; then
  echo "== API-et =="
  start
  KREV_OCCT=1 node test/api-prove.mjs || rod=1
fi
if [ "$HVA" = flate ] || [ "$HVA" = alle ]; then
  echo "== Flaten =="
  start
  KREV_OCCT=1 BILDER="$LOGG/bilder" node test/flate-prove.mjs || rod=1
fi
if [ "$HVA" = samtale ] || [ "$HVA" = alle ]; then
  echo "== Samtalen =="
  start
  BILDER="$LOGG/bilder" node test/samtale-prove.mjs || rod=1
fi
if [ "$HVA" = skille ] || [ "$HVA" = alle ]; then
  echo "== Skillet mellom kontaktene =="
  test/okt-prove/prov.sh || rod=1
fi
if [ "$rod" != 0 ]; then
  docker logs --tail 40 cadifai-solidcraft-prove 2>&1 | sed 's/^/      /'
  echo "Prøvene er røde. Logger og skjermbilder: $LOGG"
else
  echo "Prøvene er grønne."
fi
exit "$rod"
