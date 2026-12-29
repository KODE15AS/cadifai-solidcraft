// Falsk Kontakter for prøvene: OIDC med kode og PKCE (S256), ID-token
// signert med ES256, userinfo med firmaer og rettigheter, og utlogging.
// Oppfører seg som `kontakter/docs/koble-til-kontakter.md` beskriver,
// men uten passkey: den som er «logget inn», velges med /prove/person.
//
// Bruk:  node falsk-kontakter.mjs <port> [adressen den lytter på]

import http from 'node:http'
import crypto from 'node:crypto'

const port = Number(process.argv[2] || 18521)
const utsteder = `http://127.0.0.1:${port}`
const { privateKey, publicKey } = crypto.generateKeyPairSync('ec', { namedCurve: 'P-256' })
const jwk = { ...publicKey.export({ format: 'jwk' }), kid: 'prove-1', use: 'sig', alg: 'ES256' }

const RETT = 'cadifai-solidcraft:bruk'
const personer = {
  kari: { sub: '12', name: 'Kari Fjord', firmaer: [{ id: 3, navn: 'Fjordlys Design AS', roller: [] }], rettigheter: [{ rettighet: RETT, gyldig_til: null }] },
  ola: { sub: '13', name: 'Ola Berg', firmaer: [{ id: 7, navn: 'Bergverk Mek AS', roller: [] }], rettigheter: [{ rettighet: RETT, gyldig_til: null }] },
  gjest: { sub: '14', name: 'Gjest Uten', firmaer: [{ id: 3, navn: 'Fjordlys Design AS', roller: [] }], rettigheter: [] },
  flere: { sub: '15', name: 'Nina To', firmaer: [{ id: 3, navn: 'Fjordlys Design AS', roller: [] }, { id: 7, navn: 'Bergverk Mek AS', roller: [] }], rettigheter: [{ rettighet: RETT, gyldig_til: null }] },
}

let innlogget = 'kari' // null: ingen er logget inn
const koder = new Map()
const tokens = new Map()
const b64 = (x) => Buffer.from(x).toString('base64url')

function idToken(krav) {
  const inn = `${b64(JSON.stringify({ alg: 'ES256', kid: 'prove-1', typ: 'JWT' }))}.${b64(JSON.stringify(krav))}`
  const sig = crypto.sign('sha256', Buffer.from(inn), { key: privateKey, dsaEncoding: 'ieee-p1363' })
  return `${inn}.${sig.toString('base64url')}`
}

function json(res, status, data) {
  res.writeHead(status, { 'content-type': 'application/json' })
  res.end(JSON.stringify(data))
}

async function kropp(req) {
  let t = ''
  for await (const b of req) t += b
  return t
}

http
  .createServer(async (req, res) => {
    const url = new URL(req.url, utsteder)
    const sti = url.pathname
    if (sti === '/.well-known/openid-configuration') {
      return json(res, 200, { issuer: utsteder, authorization_endpoint: `${utsteder}/oidc/authorize`, token_endpoint: `${utsteder}/oidc/token`, userinfo_endpoint: `${utsteder}/oidc/userinfo`, jwks_uri: `${utsteder}/oidc/jwks`, end_session_endpoint: `${utsteder}/oidc/logout`, kode15_sjekk_sekunder: 10 })
    }
    if (sti === '/oidc/jwks') return json(res, 200, { keys: [jwk] })
    if (sti === '/prove/person') {
      const hvem = url.searchParams.get('hvem')
      innlogget = hvem && personer[hvem] ? hvem : null
      // Som en utlogging: gamle tokens gjelder ikke. Med behold=1 er flere logget inn samtidig.
      if (!url.searchParams.has('behold')) tokens.clear()
      return json(res, 200, { innlogget })
    }
    if (sti === '/oidc/authorize') {
      const q = url.searchParams
      const tilbake = new URL(q.get('redirect_uri'))
      tilbake.searchParams.set('state', q.get('state') || '')
      tilbake.searchParams.set('iss', utsteder)
      if (q.get('client_id') !== 'cadifai-solidcraft' || q.get('code_challenge_method') !== 'S256' || !q.get('code_challenge')) {
        tilbake.searchParams.set('error', 'invalid_request')
      } else if (!innlogget) {
        if (q.get('prompt') === 'none') tilbake.searchParams.set('error', 'login_required')
        else {
          // Den ekte Kontakter viser innloggingen her. Prøven logger inn Kari.
          res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' })
          return res.end(`<!doctype html><title>Falsk Kontakter</title><h1>Logg inn (prøve)</h1><form method="get" action="/prove/logg-inn"><input type="hidden" name="videre" value="${encodeURIComponent(req.url)}"><button id="logg-inn">Logg inn som Kari</button></form>`)
        }
      } else {
        const kode = crypto.randomBytes(16).toString('hex')
        koder.set(kode, { hvem: innlogget, challenge: q.get('code_challenge'), nonce: q.get('nonce'), redirect: q.get('redirect_uri') })
        tilbake.searchParams.set('code', kode)
      }
      res.writeHead(302, { location: tilbake.toString() })
      return res.end()
    }
    if (sti === '/prove/logg-inn') {
      innlogget = 'kari'
      res.writeHead(302, { location: decodeURIComponent(url.searchParams.get('videre')) })
      return res.end()
    }
    if (sti === '/oidc/token' && req.method === 'POST') {
      const p = new URLSearchParams(await kropp(req))
      const k = koder.get(p.get('code'))
      koder.delete(p.get('code'))
      if (req.headers.authorization || p.has('client_secret')) return json(res, 401, { error: 'invalid_client' })
      const utfordring = crypto.createHash('sha256').update(p.get('code_verifier') || '').digest('base64url')
      if (!k || utfordring !== k.challenge || p.get('redirect_uri') !== k.redirect || p.get('client_id') !== 'cadifai-solidcraft') return json(res, 400, { error: 'invalid_grant' })
      const tilgang = crypto.randomBytes(24).toString('hex')
      tokens.set(tilgang, k.hvem)
      const naa = Math.floor(Date.now() / 1000)
      return json(res, 200, { access_token: tilgang, token_type: 'Bearer', expires_in: 3600, id_token: idToken({ iss: utsteder, aud: 'cadifai-solidcraft', sub: personer[k.hvem].sub, nonce: k.nonce, iat: naa, exp: naa + 600 }) })
    }
    if (sti === '/oidc/userinfo') {
      const hvem = tokens.get((req.headers.authorization || '').replace(/^Bearer /, ''))
      if (!hvem) return json(res, 401, { error: 'invalid_token' })
      return json(res, 200, { ...personer[hvem], email: 'skal-ikke-lagres@example.no', phone_number: '+4700000000' })
    }
    if (sti === '/oidc/logout') {
      innlogget = null
      tokens.clear()
      res.writeHead(302, { location: url.searchParams.get('post_logout_redirect_uri') || '/' })
      return res.end()
    }
    json(res, 404, { error: 'not_found' })
  })
  .listen(port, process.argv[3] || '127.0.0.1', () => console.log(`Falsk Kontakter på ${utsteder}`))
