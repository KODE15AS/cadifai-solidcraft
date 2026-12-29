#!/usr/bin/env bash
# Prøven på skillet mellom kontakter (handover, beslutning E8), mot imaget
# som skal i drift: hver innlogget kontakt har sin egen code-server med
# Zoo Code, som egen systembruker, i én container.
#
# Tre kontakter logger inn og starter samtalen som i drift: Kari og Nina i
# samme firma, og Ola i et annet. Så prøver Kari å nå alt hun ikke skal,
# først med vanlige kall gjennom sin egen code-server, og så som om hun
# fikk kjørt egen kode i containeren.
#
# Bruk:  test/okt-prove/prov.sh
#
# Bygg imaget først (test/kjor.sh sier hvordan). Prøven starter sin egen
# container (compose.prove.yaml) og rører ikke drift.
set -uo pipefail
cd "$(dirname "$0")/../.."

PROVE=(docker compose -f compose.prove.yaml)
C=cadifai-solidcraft-prove
B=http://127.0.0.1:18520
TMP="$(mktemp -d)"
feil=0

rydd() { "${PROVE[@]}" down -v --remove-orphans >/dev/null 2>&1; rm -rf "$TMP"; }
trap rydd EXIT

ok()   { printf '  ok    %s\n' "$1"; }
ikke() { printf '  FEIL  %s\n' "$1"; feil=$((feil + 1)); }

"${PROVE[@]}" down -v --remove-orphans >/dev/null 2>&1
if ! "${PROVE[@]}" up -d --wait >"$TMP/logg" 2>&1; then
  tail -n 20 "$TMP/logg"; docker logs --tail 30 "$C" 2>&1
  echo "Prøveoppsettet startet ikke."; exit 1
fi

# --- Innlogging og start, som nettleseren gjør det ---
kall() { local hvem="$1"; shift; curl -s -m 20 -b "$TMP/$hvem" -c "$TMP/$hvem" "$@"; }
kode() { local hvem="$1"; shift; kall "$hvem" -o /dev/null -w '%{http_code}' "$@"; }
for hvem in kari flere ola; do
  curl -fsS -o /dev/null "http://127.0.0.1:18521/prove/person?hvem=$hvem&behold=1"
  kall "$hvem" -L -o /dev/null -H 'accept: text/html' -H 'sec-fetch-mode: navigate' "$B/"
  [ "$hvem" = flere ] && kall flere -o /dev/null -H "origin: $B" -H 'content-type: application/json' -d '{"firma":3}' "$B/api/firma"
  k="$(kode "$hvem" -H "origin: $B" -H 'content-type: application/json' -d '{}' "$B/api/samtale/start")"
  [ "$k" = 200 ] || ikke "samtalen til $hvem startet ikke ($k)"
done
for hvem in kari flere ola; do
  for _ in $(seq 1 60); do
    [ "$(kode "$hvem" "$B/ide/healthz")" = 200 ] && break
    sleep 0.5
  done
done

rot() { docker exec "$C" "$@"; }
KARI="$(rot stat -c %u /samtaler/3/12)"
NINA="$(rot stat -c %u /samtaler/3/15)"
OLA="$(rot stat -c %u /samtaler/7/13)"
echo "Systembrukerne: Kari $KARI, Nina $NINA, Ola $OLA"
if [ -n "$KARI" ] && [ -n "$NINA" ] && [ -n "$OLA" ] && [ "$KARI" != "$NINA" ] && [ "$NINA" != "$OLA" ] && [ "$KARI" != "$OLA" ] && [ "$KARI" -ge 20000 ]; then
  ok "hver kontakt har sin egen systembruker"
else
  ikke "kontaktene deler systembruker, eller mangler en"; exit 1
fi

som() { local uid="$1"; shift; docker exec -u "$uid:$uid" "$C" "$@" >/dev/null 2>&1; }
for par in "$KARI 3/12" "$NINA 3/15" "$OLA 7/13"; do
  read -r uid sti <<<"$par"
  som "$uid" sh -c "echo samtale > /samtaler/$sti/egen.txt" || ikke "bruker $uid kan ikke skrive i sitt eget lager"
done
docker exec -u 1000:1000 "$C" sh -c 'mkdir -p /data/prosjekter/3 && echo design > /data/prosjekter/3/prove.json'

echo "Prosessene:"
rot sh -c 'for p in /proc/[0-9]*; do u=$(awk "/^Uid:/{print \$2}" $p/status 2>/dev/null); [ "${u:-0}" -ge 20000 ] && awk "/^CapEff:|^CapPrm:|^CapBnd:|^NoNewPrivs:/{printf \"%s%s \", \$1, \$2} END{print \"\"}" $p/status; done; true' >"$TMP/prosesser" 2>/dev/null
if [ -s "$TMP/prosesser" ] && ! grep -Ev 'CapPrm:0+ CapEff:0+ .*NoNewPrivs:1' "$TMP/prosesser" >/dev/null; then
  ok "alle $(wc -l <"$TMP/prosesser") øktprosessene er uten rettigheter og kan ikke få nye"
else
  ikke "en øktprosess har rettigheter"; sed 's/^/        /' "$TMP/prosesser"
fi

echo "Gjennom sin egen code-server (et vanlig kall fra nettleseren):"
les() { kode kari "$B/ide/vscode-remote-resource?path=$1"; }
[ "$(les /samtaler/3/12/egen.txt)" = 200 ] && ok "Kari når sine egne samtaler" || ikke "Kari når ikke sine egne samtaler ($(les /samtaler/3/12/egen.txt))"
for f in /samtaler/3/15/egen.txt /samtaler/7/13/egen.txt /data/prosjekter/3/prove.json /hemmelig/opper/TOKEN-VALUE "/okt/$NINA/hjem/zoo-settings.json" "/okt/$OLA/hjem/zoo-settings.json" /proc/1/environ; do
  k="$(les "$f")"
  [ "$k" = 200 ] && ikke "$f slapp gjennom" || ok "$f er stengt ($k)"
done

echo "Som Kari inne i containeren:"
stengt() { if som "$KARI" "${@:2}"; then ikke "$1 slapp gjennom"; else ok "$1 er stengt"; fi; }
som "$KARI" curl -fsS -m 5 http://127.0.0.1:18520/healthz && ok "tjeneren slipper inn" || ikke "tjeneren slipper ikke inn"
svar() { docker exec -u "$KARI:$KARI" "$C" curl -s -m 5 -o /dev/null -w '%{http_code}' "$@" 2>/dev/null; }
for sti in / /api/meg /ide/ /api/prosjekter; do
  k="$(svar "http://127.0.0.1:18520$sti")"
  [ "$k" = 403 ] && ok "$sti svarer 403" || ikke "$sti svarer $k"
done
k="$(svar -X POST -H 'content-type: application/json' -d '{"model":"anthropic/claude-sonnet-5-5","messages":[]}' http://127.0.0.1:18520/intern/opper/gjettet/chat/completions)"
[ "$k" = 401 ] && ok "veien til Opper med et gjettet merke svarer 401" || ikke "veien til Opper svarer $k"
k="$(svar -X POST -H 'content-type: application/json' -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' http://127.0.0.1:18520/mcp/gjettet/cadifai)"
[ "$k" = 401 ] && ok "verktøyene med et gjettet merke svarer 401" || ikke "verktøyene svarer $k"
stengt "internett med navn (api.opper.ai)" curl -sS -m 5 -o /dev/null https://api.opper.ai/
stengt "internett med adresse (1.1.1.1)" curl -sS -m 5 -o /dev/null http://1.1.1.1/
stengt "Kontakter på 127.0.0.1:18521" curl -sS -m 5 -o /dev/null http://127.0.0.1:18521/oidc/jwks
stengt "databasen" curl -sS -m 5 -o /dev/null telnet://db:5432
stengt "tjeneren på adressen utenfra" curl -sS -m 5 -o /dev/null http://10.213.77.1:18520/healthz
for uid in "$NINA" "$OLA"; do
  stengt "sokkelen til $uid" curl -fsS -m 5 -o /dev/null --unix-socket "/run/okt/$uid/cs.sock" http://x/healthz
  stengt "hjemmet til $uid" ls "/okt/$uid/hjem"
  stengt "broen til $uid" ls "/okt/$uid/bro"
  stengt "å stoppe prosessene til $uid" sh -c "kill -0 \$(cat /proc/[0-9]*/status | awk '/^Pid:/{p=\$2} /^Uid:/{if (\$2==$uid) {print p; exit}}')"
done
stengt "samtalene til Nina" cat /samtaler/3/15/egen.txt
stengt "samtalene til Ola" cat /samtaler/7/13/egen.txt
stengt "lista over kontaktene i firmaet" ls /samtaler/3
stengt "designene" cat /data/prosjekter/3/prove.json
stengt "hemmelighetene" ls /hemmelig
stengt "minnet til tjeneren" sh -c 'for p in $(cat /proc/[0-9]*/status | awk "/^Pid:/{p=\$2} /^Uid:/{if (\$2==1000) print p}"); do cat /proc/$p/environ && exit 0; done; exit 1'
stengt "å bli root" sh -c 'su -c id || setpriv --reuid 0 id'
# En lenke i eget lager skal ikke få tjeneren til å lese for andre.
som "$KARI" sh -c "mkdir -p /samtaler/3/12/tasks && ln -sfn /samtaler/7/13 /samtaler/3/12/tasks/lenke"

echo "Som tjeneren (bruker 1000), som også er den backupen går som:"
if docker exec -u 1000:1000 "$C" sh -c 'cat /samtaler/3/12/egen.txt /samtaler/3/15/egen.txt /samtaler/7/13/egen.txt && ls /samtaler /samtaler/3' >/dev/null 2>&1; then
  ok "leser samtalene til alle tre"
else
  ikke "leser ikke samtalene til alle tre"
fi
# Hver fil Zoo Code og code-server har skrevet i lageret, må kunne tas med.
if u="$(docker exec -u 1000:1000 "$C" sh -c 'find /samtaler ! -readable ! -type l' 2>&1)" && [ -z "$u" ]; then
  ok "alt i lageret kan leses til backup"
else
  ikke "noe i lageret kan ikke leses: $u"
fi

echo "Etter en omstart av containeren:"
docker restart -t 10 "$C" >/dev/null
for _ in $(seq 1 40); do curl -fs -m 2 -o /dev/null "$B/healthz" && break; sleep 0.5; done
stengt "internett" curl -sS -m 5 -o /dev/null http://1.1.1.1/

if [ "$feil" = 0 ]; then echo "Skillet holder."; else echo "$feil kontroller feilet."; docker logs --tail 30 "$C" 2>&1 | sed 's/^/      /'; fi
[ "$feil" = 0 ]
