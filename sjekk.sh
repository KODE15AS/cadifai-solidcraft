#!/usr/bin/env bash
# Sjekken til Cadifai SolidCraft. Grønn før hver commit: avslutter med 0.
#
#   tjeneren   cargo test (og ingen advarsler fra kompilatoren)
#   flaten     svelte-check (ingen feil og ingen advarsler)
#   skriptene  bash -n og node --check
#   oppsettet  docker compose config for drift og prøve
#
# Ingenting her når Kontakter, Opper eller containeren i drift. Prøvene
# ende til ende mot imaget er test/kjor.sh (krever at imaget er bygget).
set -uo pipefail
cd "$(dirname "$0")"

LOGG=$(mktemp)
trap 'rm -f "$LOGG"' EXIT
rod=0

ledd() {
  local navn=$1; shift
  if "$@" >"$LOGG" 2>&1; then
    echo "ok    $navn"
  else
    echo "RØD   $navn"
    tail -n 40 "$LOGG" | sed 's/^/      /'
    rod=1
  fi
}

uten_advarsler() {
  # En bygget kasse skriver ikke advarslene på nytt.
  (cd tjener && touch src/main.rs && cargo build --tests 2>&1 | tee /dev/stderr | (! grep -q '^warning'))
}

ledd "tjeneren: cargo test" bash -c 'cd tjener && cargo test -q'
ledd "tjeneren: ingen advarsler" uten_advarsler
ledd "flaten: svelte-check" bash -c 'cd flate && npx svelte-check --tsconfig ./tsconfig.json --fail-on-warnings'
ledd "skriptene: bash -n" bash -c 'for f in sjekk.sh test/kjor.sh test/okt-prove/prov.sh ops/*.sh; do bash -n "$f" || exit 1; done'
ledd "skriptene: node --check" bash -c 'for f in test/*.mjs hugr/oppstart-extension/*.js; do node --check "$f" || exit 1; done'
ledd "oppsettet: compose" bash -c 'docker compose config -q && docker compose -f compose.prove.yaml config -q'

if [ "$rod" = 0 ]; then
  echo "Sjekken er grønn."
else
  echo "Sjekken er rød."
fi
exit "$rod"
