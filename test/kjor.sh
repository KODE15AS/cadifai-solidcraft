#!/usr/bin/env bash
# Prøvene til Cadifai SolidCraft, ende til ende mot imaget som går i drift:
#
#   api     test/api-prove.mjs    API-et, git, diff, bilder, hugr, STEP og OCCT
#   flate   test/flate-prove.mjs  flaten i headless Chrome, med editoren
#
# Bruk:  test/kjor.sh [api|flate]      (uten valg: begge)
#
# Bygg imaget først (docker compose build). Prøven starter sin egen
# container (compose.prove.yaml) med falsk Kontakter og falsk Opper og en
# database i minnet. Den rører ikke drift, og koster ingenting hos Opper.
set -uo pipefail
cd "$(dirname "$0")/.."

HVA="${1:-begge}"
PROVE=(docker compose -f compose.prove.yaml)
LOGG="${TMPDIR:-/tmp}/cadifai-solidcraft-prove"
mkdir -p "$LOGG"
falske=()

stopp() {
  for pid in "${falske[@]:-}"; do [ -n "$pid" ] && kill "$pid" 2>/dev/null; done
  falske=()
  "${PROVE[@]}" down -v --remove-orphans >/dev/null 2>&1
}
trap stopp EXIT

start() {
  stopp
  # En container med samme navn fra utviklingen på verten står i veien.
  docker rm -f cadifai-solidcraft-prove-db cadifai-solidcraft-prove >/dev/null 2>&1
  node test/falsk-kontakter.mjs 18521 >"$LOGG/kontakter.log" 2>&1 &
  falske+=($!)
  node test/falsk-opper.mjs 18522 >"$LOGG/opper.log" 2>&1 &
  falske+=($!)
  if ! "${PROVE[@]}" up -d --wait >"$LOGG/compose.log" 2>&1; then
    tail -n 20 "$LOGG/compose.log"
    docker logs --tail 30 cadifai-solidcraft-prove 2>&1
    echo "Prøveoppsettet startet ikke."
    exit 1
  fi
}

[ -d test/node_modules ] || (cd test && npm ci --no-audit --no-fund >/dev/null)

rod=0
if [ "$HVA" = api ] || [ "$HVA" = begge ]; then
  echo "== API-et =="
  start
  KREV_OCCT=1 node test/api-prove.mjs || rod=1
fi
if [ "$HVA" = flate ] || [ "$HVA" = begge ]; then
  echo "== Flaten =="
  start
  KREV_OCCT=1 BILDER="$LOGG/bilder" node test/flate-prove.mjs || rod=1
fi
if [ "$rod" != 0 ]; then
  docker logs --tail 40 cadifai-solidcraft-prove 2>&1 | sed 's/^/      /'
  echo "Prøvene er røde. Logger og skjermbilder: $LOGG"
else
  echo "Prøvene er grønne."
fi
exit "$rod"
