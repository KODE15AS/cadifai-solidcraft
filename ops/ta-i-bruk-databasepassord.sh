#!/usr/bin/env bash
# Tar i bruk et nytt passord til databasen, etter at Bitvordr har levert
# det til secrets/postgres/PASS UTEN omstart.
#
# Passordet står to steder: i fila her og på rollen cadifai_solidcraft i
# drengen postgres. Bitvordr bytter bare fila. Leveres et nytt passord
# med omstart, kommer tjeneren derfor ikke inn i databasen, og Bitvordr
# setter den gamle fila tilbake (truffet 29.12.2026). Rekkefølgen er:
#
#   1. Lagre den nye verdien i Bitvordr (cadifai-solidcraft/postgres).
#   2. «Installer på Raven» på raden i https://bitvordr.kode15.app,
#      altså uten omstart. Tjeneren går videre på forbindelsene den har.
#   3. Dette skriptet: setter passordet fra fila på rollen, starter
#      drengen på nytt og venter til den er frisk.
#
# Passordet går på stdin til psql og skrives aldri ut. Krever docker på
# raven (superbrukeren i postgres nås bare med docker exec).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

ROLLE=cadifai_solidcraft
FIL=secrets/postgres/PASS
PG_CONTAINER="${PG_CONTAINER:-postgres}"

feil() { printf 'Feil: %s\n' "$*" >&2; exit 1; }

[ -r "$FIL" ] || feil "fant ikke $FIL"
PASSORD="$(tr -d '\r\n' < "$FIL")"
[ "${#PASSORD}" -ge 16 ] || feil "$FIL er tom eller for kort (${#PASSORD} tegn)"
[ "$(docker inspect -f '{{.State.Running}}' "$PG_CONTAINER" 2>/dev/null || true)" = "true" ] \
  || feil "containeren $PG_CONTAINER kjører ikke"

# Enkle anførselstegn dobles. Med standard_conforming_strings (standard)
# er alt annet bokstavelig.
printf "ALTER ROLE \"%s\" PASSWORD '%s';\n" "$ROLLE" "${PASSORD//\'/\'\'}" \
  | docker exec -i "$PG_CONTAINER" psql -U postgres -v ON_ERROR_STOP=1 -qtAX >/dev/null
echo "Passordet fra $FIL er satt på rollen $ROLLE."

docker compose restart cadifai-solidcraft >/dev/null 2>&1
for _ in $(seq 1 90); do
  helse="$(docker inspect -f '{{.State.Health.Status}}' cadifai-solidcraft 2>/dev/null || true)"
  [ "$helse" = healthy ] && break
  sleep 1
done
[ "$helse" = healthy ] || { docker logs --tail 5 cadifai-solidcraft 2>&1 | sed 's/^/  /'; feil "drengen ble ikke frisk ($helse)"; }
echo "Drengen er startet på nytt og er frisk."
