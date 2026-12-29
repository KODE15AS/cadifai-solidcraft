#!/usr/bin/env bash
# Prøve for etappe 2: skillet mellom kontakter når hver har sin egen
# code-server med Zoo Code, som egen systembruker, i én container.
#
# Bruk:  test/okt-prove/prov.sh          skillet (filer og nett)
#        test/okt-prove/prov.sh vindu    også Zoo Code og minnet, med et vindu per kontakt
#
# Krever imaget `blogeditor:latest` på maskinen (code-server og Zoo Code
# hentes derfra). Prøven starter sin egen container og fjerner den
# etterpå. Den rører verken drift eller Blogeditor.
set -uo pipefail
cd "$(dirname "$0")"

NAVN=cadifai-okt-prove
feil=0

rydd() { docker rm -f "$NAVN" >/dev/null 2>&1; }
trap rydd EXIT

ok()   { printf '  ok    %s\n' "$1"; }
ikke() { printf '  FEIL  %s\n' "$1"; feil=$((feil + 1)); }

rydd
docker build -q -t "$NAVN:latest" . >/dev/null || { echo "Imaget lot seg ikke bygge."; exit 1; }
# Rettighetene tjeneren trenger som root ved oppstart: bytte bruker
# (SETUID, SETGID), stenge nettet (NET_ADMIN) og lage mappene til
# kontaktene (CHOWN, DAC_OVERRIDE, FOWNER).
docker run -d --name "$NAVN" --cap-drop ALL \
  --cap-add SETUID --cap-add SETGID --cap-add NET_ADMIN \
  --cap-add CHOWN --cap-add DAC_OVERRIDE --cap-add FOWNER \
  --security-opt no-new-privileges:true \
  -p 127.0.0.1:18531:9001 -p 127.0.0.1:18532:9002 "$NAVN:latest" >/dev/null || exit 1

for _ in $(seq 1 40); do
  curl -fs -m 2 -o /dev/null "http://127.0.0.1:18531/healthz" && curl -fs -m 2 -o /dev/null "http://127.0.0.1:18532/healthz" && break
  sleep 0.5
done

# Det en kunde når med et vanlig kall gjennom sin egen code-server.
les() { curl -s -m 8 -o /dev/null -w '%{http_code}' "http://127.0.0.1:18531/vscode-remote-resource?path=$1"; }
echo "Gjennom code-server til kontakt a:"
[ "$(les /data/samtaler/a/egen.txt)" = 200 ] && ok "egne samtaler slipper inn" || ikke "egne samtaler slipper ikke inn"
for f in /data/samtaler/b/egen.txt /data/prosjekter/firma1.json /hemmelig/opper /okt/b/data/User/settings.json; do
  k="$(les "$f")"
  [ "$k" = 200 ] && ikke "$f slapp gjennom" || ok "$f er stengt ($k)"
done

# Det kontakt a når om kunden skulle få kjørt egen kode i containeren.
som_a() { docker exec "$NAVN" setpriv --reuid 20001 --regid 20001 --clear-groups "$@" >/dev/null 2>&1; }
echo "Som kontakt a inne i containeren:"
som_a curl -fsS -m 5 http://127.0.0.1:8520/ && ok "tjeneren på 127.0.0.1:8520 slipper inn" || ikke "tjeneren på 127.0.0.1:8520 slipper ikke inn"
stengt() { if som_a "${@:2}"; then ikke "$1 slapp gjennom"; else ok "$1 er stengt"; fi; }
stengt "internett med navn (api.opper.ai)" curl -sS -m 5 -o /dev/null https://api.opper.ai/
stengt "internett med adresse (1.1.1.1)" curl -sS -m 5 -o /dev/null http://1.1.1.1/
stengt "vinduet til kontakt b (port 9002)" curl -sS -m 5 -o /dev/null http://127.0.0.1:9002/
stengt "sokkelen til kontakt b" curl -fsS -m 5 -o /dev/null --unix-socket /run/okt/b/cs.sock http://x/healthz
stengt "samtalene til kontakt b" cat /data/samtaler/b/egen.txt
stengt "designene" cat /data/prosjekter/firma1.json
stengt "nøkkelen til Opper" cat /hemmelig/opper

echo "Som tjeneren (bruker 1000):"
if docker exec "$NAVN" setpriv --reuid 1000 --regid 1000 --clear-groups cat /data/samtaler/a/egen.txt /data/samtaler/b/egen.txt >/dev/null 2>&1; then
  ok "leser samtalene til begge kontaktene"
else
  ikke "leser ikke samtalene til begge kontaktene"
fi

if [ "${1:-}" = vindu ]; then
  echo "Med et vindu per kontakt:"
  # Vinduene står oppe i 40 sekunder. Det måles mens de er åpne.
  (cd .. && node okt-prove/vindu.mjs 40) &
  vindu=$!
  sleep 30
  for k in a b; do
    if docker exec "$NAVN" test -d "/data/samtaler/$k/settings" -a -d "/data/samtaler/$k/tasks"; then
      ok "Zoo Code har startet hos kontakt $k, med lageret i /data/samtaler/$k"
    else
      ikke "Zoo Code har ikke laget lageret hos kontakt $k"
    fi
  done
  docker exec "$NAVN" awk '/^anon /{printf "  minne for to kontakter med åpent vindu: %d MB\n", $2/1048576}' /sys/fs/cgroup/memory.stat
  wait "$vindu" || ikke "vinduene lot seg ikke åpne"
fi

if [ "$feil" -eq 0 ]; then echo "Alt besto."; else echo "$feil feil."; fi
exit "$feil"
