# Prøve for etappe 2: én code-server med Zoo Code per innlogget kontakt,
# hver som sin egen systembruker, i én container (norm «container»).
#
# Bygger på imaget til Blogeditor, som alt har code-server og Zoo Code
# pinnet og det blanke UI-et lagt inn. Det er bare en prøve: det ferdige
# imaget til Cadifai får sine egne pinninger.
FROM blogeditor:latest

USER root
RUN apt-get update \
  && apt-get install -y --no-install-recommends nftables socat procps \
  && rm -rf /var/lib/apt/lists/*

# Utvidelsene ligger i hjemmemappen til `coder` hos Blogeditor, lukket for
# andre. Her deles de av alle øktene, så de flyttes ut og gjøres lesbare.
# Bare Zoo Code tas med: oppstartsutvidelsen snakker med Blogeditors tjener.
RUN install -d /opt/utvidelser \
  && cp -a /home/coder/.local/share/code-server/extensions/zoocodeorganization.zoo-code-* /opt/utvidelser/ \
  && python3 -c "import json; \
k = json.load(open('/home/coder/.local/share/code-server/extensions/extensions.json')); \
z = [x for x in k if x['identifier']['id'] == 'zoocodeorganization.zoo-code']; \
[x['location'].update(path='/opt/utvidelser/' + x['relativeLocation']) for x in z]; \
json.dump(z, open('/opt/utvidelser/extensions.json', 'w'))" \
  && chown -R root:root /opt/utvidelser && chmod -R a+rX,go-w /opt/utvidelser

COPY start.sh /opt/okt-prove/start.sh
ENTRYPOINT ["dumb-init", "--"]
CMD ["bash", "/opt/okt-prove/start.sh"]
