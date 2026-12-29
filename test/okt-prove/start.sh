#!/usr/bin/env bash
# Kjører som root i prøvecontaineren og gjør det tjeneren skal gjøre i
# etappe 2: stenger nettet for øktbrukerne, og starter én code-server per
# kontakt som egen systembruker.
#
#   bruker 1000        står for tjeneren (MCP og veien til Opper på 127.0.0.1:8520)
#   bruker 20001/20002 kontakt a og b, i hvert sitt firma
set -euo pipefail

TJENER_UID=1000
TJENER_GID=1000

# Øktbrukerne når bare tjeneren på 127.0.0.1:8520. Alt annet nett er
# stengt for dem: internett, Øst-Vest, Postgres og de andre øktene.
nft -f - <<'EOF'
table inet okt {
  chain ut {
    type filter hook output priority 0; policy accept;
    meta skuid 20000-29999 oifname "lo" tcp dport 8520 accept
    meta skuid 20000-29999 reject
  }
}
EOF

# Det tjeneren eier, og som ingen økt skal nå: designene og nøkkelen.
install -d -m 700 -o "$TJENER_UID" -g "$TJENER_GID" /data/prosjekter
echo "design firma 1" > /data/prosjekter/firma1.json
chown "$TJENER_UID:$TJENER_GID" /data/prosjekter/firma1.json
install -d -m 700 /hemmelig
echo "ikke-en-ekte-nokkel" > /hemmelig/opper

# Tjeneren. Her bare noe som svarer på 8520.
install -d -o "$TJENER_UID" -g "$TJENER_GID" /tmp/tjener
echo "tjeneren svarer" > /tmp/tjener/index.html
setpriv --reuid "$TJENER_UID" --regid "$TJENER_GID" --clear-groups \
  python3 -m http.server 8520 --bind 127.0.0.1 --directory /tmp/tjener >/dev/null 2>&1 &

start_okt() {
  local navn="$1" uid="$2" port="$3"
  local hjem="/okt/$navn" lager="/data/samtaler/$navn" kjor="/run/okt/$navn"

  # Hjem og samtalelager: bare kontakten selv, og tjeneren gjennom gruppen
  # (tjeneren leser samtalene for lista, kostnaden og innsynet til de andre
  # på prosjektet).
  install -d -m 750 -o "$uid" -g "$TJENER_GID" "$hjem" "$lager" "$kjor"
  install -d -m 750 -o "$uid" -g "$TJENER_GID" "$hjem/data" "$hjem/data/User" "$hjem/tom"
  echo "samtale hos $navn" > "$lager/egen.txt"
  chown "$uid:$TJENER_GID" "$lager/egen.txt"
  cat > "$hjem/data/User/settings.json" <<EOF
{
  "security.workspace.trust.enabled": false,
  "telemetry.telemetryLevel": "off",
  "update.mode": "none",
  "extensions.ignoreRecommendations": true,
  "git.enabled": false,
  "zoo-code.customStoragePath": "$lager"
}
EOF
  chown "$uid:$TJENER_GID" "$hjem/data/User/settings.json"

  # code-server lytter på en sokkel i en mappe bare kontakten og tjeneren
  # kommer inn i. Den har ingen port, så ingen annen økt når den. Sokkelen
  # selv er åpen (666): det er mappen som stenger.
  # Kontakten har sin egen gruppe, ikke tjenerens. Mappene over har
  # tjenerens gruppe, så tjeneren kommer inn i dem og leser det økten
  # skriver. Andre økter kommer ikke inn i mappene.
  HOME="$hjem" setpriv --reuid "$uid" --regid "$uid" --clear-groups --no-new-privs \
    code-server --socket "$kjor/cs.sock" --socket-mode 666 --auth none \
      --disable-telemetry --disable-update-check \
      --user-data-dir "$hjem/data" --extensions-dir /opt/utvidelser "$hjem/tom" \
      >"$kjor/logg.txt" 2>&1 &

  # Tjeneren sender vinduet videre til sokkelen. Her gjør socat det.
  setpriv --reuid "$TJENER_UID" --regid "$TJENER_GID" --clear-groups \
    socat "TCP-LISTEN:$port,fork,reuseaddr" "UNIX-CONNECT:$kjor/cs.sock" &
}

install -d -m 711 /okt /run/okt /data/samtaler
start_okt a 20001 9001
start_okt b 20002 9002
echo "øktene a og b er startet"
wait
