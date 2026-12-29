#!/usr/bin/env bash
# Nattlig backup av Cadifai SolidCraft: ett arkiv med alle bare-repoene i
# data/prosjekter og ett med samtalene i data/samtaler, komprimert og
# kryptert med age.
#
# Filer:  prosjekter-ÅÅÅÅ-MM-DD.tar.zst.age
#         samtaler-ÅÅÅÅ-MM-DD.tar.zst.age
#
# Designene bor i Git, og bare her. Prosjektregisteret og forbruksloggen
# ligger i databasen cadifai_solidcraft, som drengen postgres tar backup
# av (postgres/backup-db.sh). De to hører sammen og bruker samme nøkkel.
# Bilder, eksporter og arbeidstrær er ikke med: de lages på nytt fra Git.
#
# Gjenoppretting (privat nøkkel: ~/.config/postgres/age.key):
#   docker compose stop
#   age -d -i ~/.config/postgres/age.key prosjekter-ÅÅÅÅ-MM-DD.tar.zst.age \
#     | zstd -d | tar -x -C ~/dev/cadifai-solidcraft/data
#   docker compose start
# og databasen etter postgres/backup-db.sh fra samme natt.
#
# Samtalene eies av systembrukeren til hver kontakt, og numrene står i
# databasen (tabellen kontakt_bruker). De pakkes derfor ut som root, med
# eierne fra arkivet, mens tjenesten er stoppet:
#   age -d -i ~/.config/postgres/age.key samtaler-ÅÅÅÅ-MM-DD.tar.zst.age | zstd -d \
#     | docker run --rm -i -v ~/dev/cadifai-solidcraft/data:/d debian:trixie-slim \
#         tar -x --numeric-owner -p -C /d
#
# Miljøvariabler:
#   DATA                 mappen med prosjekter/ (standard: ../data)
#   BACKUP_DIR           mappen for filene (standard: ~/cadifai-solidcraft-backup)
#   AGE_RECIPIENT_FILE   fila med den offentlige nøkkelen
#                        (standard: ~/.config/postgres/age-recipient.txt)
#
# Filer eldre enn 30 dager slettes.
set -euo pipefail

HER="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DATA="${DATA:-$HER/../data}"
BACKUP_DIR="${BACKUP_DIR:-$HOME/cadifai-solidcraft-backup}"
AGE_RECIPIENT_FILE="${AGE_RECIPIENT_FILE:-$HOME/.config/postgres/age-recipient.txt}"
DAGER=30
PATH="$HOME/.local/bin:$PATH"

feil() { printf 'Feil: %s\n' "$*" >&2; exit 1; }

command -v age >/dev/null || feil "fant ikke age"
command -v zstd >/dev/null || feil "fant ikke zstd"
[ -r "$AGE_RECIPIENT_FILE" ] || feil "fant ikke nøkkelfila $AGE_RECIPIENT_FILE (den offentlige age-nøkkelen)"
MOTTAKER="$(awk '/^age1/ {print; exit}' "$AGE_RECIPIENT_FILE")"
[ -n "$MOTTAKER" ] || feil "$AGE_RECIPIENT_FILE inneholder ingen offentlig age-nøkkel (age1...)"
[ -d "$DATA/prosjekter" ] || feil "fant ikke $DATA/prosjekter"

umask 077
mkdir -p "$BACKUP_DIR"
chmod 700 "$BACKUP_DIR"

# pakk <mappen i DATA> [flere valg til tar]: ett arkiv, i MAL.
# Git skriver objekter og referanser atomisk, så et arkiv tatt mens
# tjeneren går, er et gyldig repo. En fil som forsvinner underveis
# (pakking), gir avslutningskode 1 fra tar og er ikke en feil.
pakk() {
  local hva="$1"; shift
  MAL="$BACKUP_DIR/$hva-$(date +%F).tar.zst.age"
  set +e
  tar -c -C "$DATA" --warning=no-file-changed --warning=no-file-removed "$@" "$hva" 2>"$MAL.logg" \
    | zstd -q -T0 -10 | age -r "$MOTTAKER" > "$MAL.tmp"
  local koder=("${PIPESTATUS[@]}")
  set -e
  [ ! -s "$MAL.logg" ] || sed "s/^/$hva: /" "$MAL.logg" >&2
  rm -f "$MAL.logg"
  if [ "${koder[0]}" -gt 1 ] || [ "${koder[1]}" -ne 0 ] || [ "${koder[2]}" -ne 0 ] || [ ! -s "$MAL.tmp" ]; then
    rm -f "$MAL.tmp"
    feil "backup av $hva feilet (tar ${koder[0]}, zstd ${koder[1]}, age ${koder[2]})"
  fi
  mv "$MAL.tmp" "$MAL"
  find "$BACKUP_DIR" -maxdepth 1 -name "$hva-*.tar.zst.age" -mtime "+$DAGER" -delete
}

# Samtalene eies av kontaktene. Kan en fil der ikke leses, skrives det i
# loggen, og resten tas med: én kontakt skal ikke kunne stoppe backupen.
if [ -d "$DATA/samtaler" ]; then
  pakk samtaler --numeric-owner --ignore-failed-read
  printf '%s  %s  %s kontakter, %s byte\n' "$(date '+%F %T')" "$(basename "$MAL")" "$(find "$DATA/samtaler" -mindepth 2 -maxdepth 2 -type d | wc -l)" "$(stat -c %s "$MAL")"
fi

pakk prosjekter

ANTALL="$(find "$DATA/prosjekter" -mindepth 2 -maxdepth 2 -name '*.git' | wc -l)"
printf '%s  %s  %s prosjekter, %s byte\n' "$(date '+%F %T')" "$(basename "$MAL")" "$ANTALL" "$(stat -c %s "$MAL")"
