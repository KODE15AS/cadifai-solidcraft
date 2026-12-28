//! Innlogging gjennom Kontakter (OIDC med kode og PKCE, offentlig klient).
//!
//! Fasiten er `kontakter/docs/koble-til-kontakter.md`. Mønsteret er det
//! samme som i `blogeditor`.
//!
//! - Nettleseren går til `oidc/authorize` og `oidc/logout` hos Kontakter.
//!   Kodebyttet, `oidc/userinfo` og nøklene hentes av tjeneren over
//!   Øst-Vest (`http://kontakter.rutr.kode15.app`, norm «rutr»).
//! - `cadifai-solidcraft:bruk` er den ene rettigheten. Firmaene personen
//!   er knyttet til i Kontakter, er kundene hen kan arbeide for
//!   (firma-id er tenant-id).
//! - Øktene ligger bare i minnet og varer like lenge som tilgangstokenet
//!   (1 time). Det finnes ingen refresh-tokens: en ny økt hentes med
//!   `prompt=none` i en skjult ramme før den gamle går ut. Siden lastes
//!   aldri på nytt av seg selv, for da ville et ulagret design gått tapt.
//! - `sub` er den faste id-en til personen, `name` til visning. E-post og
//!   telefon leses ikke og lagres ikke.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{miljo, App};

/// Informasjonskapselen lever lenger enn økten bak den. Det er ikke den
/// som slipper noen inn, bare navnet på økten.
const KAKE_ALDER: u64 = 7 * 24 * 3600;
const VENTETID: Duration = Duration::from_secs(600);
/// `/oidc/logg-inn` er åpen for alle. Taket hindrer at noen fyller minnet
/// med innlogginger som aldri fullføres.
const MAKS_VENTENDE: usize = 500;
const MAKS_OKTER: usize = 500;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Firma {
    pub id: i64,
    pub navn: String,
}

/// Den som er logget inn, slik Kontakter beskrev hen sist vi spurte.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    /// `sub` fra Kontakter. Fast, også når navnet endres.
    pub id: String,
    pub navn: String,
    pub kan_bruke: bool,
    pub firmaer: Vec<Firma>,
    /// Firmaet personen arbeider for nå. `None` når hen ikke er knyttet
    /// til noe firma i Kontakter.
    pub firma: Option<Firma>,
}

impl Person {
    /// Navnet slik det står i revisjonene.
    pub fn visningsnavn(&self) -> String {
        if self.navn.is_empty() {
            format!("Person {}", self.id)
        } else {
            self.navn.clone()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stille {
    /// Prøv `prompt=none` først. Svarer Kontakter at personen må logge
    /// inn, går vi videre til vanlig innlogging.
    Forst,
    /// Fornyelsen i den skjulte rammen: bare `prompt=none`.
    Bare,
    Nei,
}

struct Ventende {
    verifier: String,
    nonce: String,
    til: String,
    stille: Stille,
    laget: Instant,
}

struct Okt {
    tilgang: String,
    person: Person,
    /// Firmaet personen har valgt. Følger med når økten fornyes.
    valgt_firma: Option<i64>,
    utloper: Instant,
    sjekket: Instant,
}

pub struct Innlogging {
    /// `iss`, og adressen nettleseren går til.
    utsteder: String,
    /// Adressen tjeneren når Kontakter på over Øst-Vest.
    intern: String,
    klient: String,
    tilbake: String,
    hjem: String,
    rettighet: String,
    /// `__Host-` og `Secure` krever HTTPS. Prøveoppsettet går over HTTP.
    sikker: bool,
    http: reqwest::Client,
    sjekk: Mutex<Option<Duration>>,
    nokler: tokio::sync::RwLock<Vec<Value>>,
    ventende: Mutex<HashMap<String, Ventende>>,
    okter: Mutex<HashMap<String, Okt>>,
}

fn tilfeldig() -> String {
    let mut b = [0u8; 32];
    rand::rng().fill_bytes(&mut b);
    URL_SAFE_NO_PAD.encode(b)
}

fn naa_unix() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn har(info: &Value, rettighet: &str, naa: chrono::DateTime<chrono::Utc>) -> bool {
    info["rettigheter"].as_array().is_some_and(|liste| {
        liste.iter().any(|r| {
            r["rettighet"].as_str() == Some(rettighet)
                && match &r["gyldig_til"] {
                    Value::Null => true,
                    Value::String(til) => chrono::DateTime::parse_from_rfc3339(til).is_ok_and(|t| t.with_timezone(&chrono::Utc) > naa),
                    _ => false,
                }
        })
    })
}

/// Leser personen ut av svaret fra `oidc/userinfo`. Rettigheten gjelder
/// når den ikke har sluttid, eller sluttiden ligger fram i tid.
pub fn person_fra_userinfo(info: &Value, rettighet: &str, naa: chrono::DateTime<chrono::Utc>) -> Option<Person> {
    let sub = match &info["sub"] {
        Value::String(s) if !s.is_empty() => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let firmaer: Vec<Firma> = info["firmaer"]
        .as_array()
        .map(|liste| {
            liste
                .iter()
                .filter_map(|f| Some(Firma { id: f["id"].as_i64()?, navn: f["navn"].as_str().unwrap_or("").trim().to_string() }))
                .collect()
        })
        .unwrap_or_default();
    Some(Person {
        id: sub,
        navn: info["name"].as_str().unwrap_or("").trim().to_string(),
        kan_bruke: har(info, rettighet, naa),
        firma: firmaer.first().cloned(),
        firmaer,
    })
}

/// Bare stier i tjenesten godtas som mål etter innlogging.
fn trygg_sti(til: Option<String>) -> String {
    til.filter(|t| t.starts_with('/') && !t.starts_with("//") && !t.contains('\\') && !t.starts_with("/oidc/logg-"))
        .unwrap_or_else(|| "/".into())
}

/// Sjekker signaturen (ES256) og kravene i ID-tokenet. Tokenet hentes
/// over Øst-Vest uten TLS, så signaturen kan ikke hoppes over.
pub fn sjekk_id_token(id_token: &str, nokler: &[Value], utsteder: &str, klient: &str, nonce: &str, naa: i64) -> Result<String, String> {
    use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
    let deler: Vec<&str> = id_token.split('.').collect();
    let [hode, nyttelast, signatur] = deler.as_slice() else {
        return Err("ugyldig id_token".into());
    };
    let les = |del: &str| -> Result<Value, String> {
        let b = URL_SAFE_NO_PAD.decode(del).map_err(|e| e.to_string())?;
        serde_json::from_slice(&b).map_err(|e| e.to_string())
    };
    let hode = les(hode)?;
    if hode["alg"] != "ES256" {
        return Err(format!("id_token er signert med {}, ikke ES256", hode["alg"]));
    }
    let kid = hode["kid"].as_str();
    let nokkel = nokler
        .iter()
        .find(|n| n["kty"] == "EC" && n["crv"] == "P-256" && (kid.is_none() || n["kid"].as_str() == kid))
        .ok_or("fant ikke nøkkelen id_token er signert med")?;
    let koord = |n: &str| URL_SAFE_NO_PAD.decode(nokkel[n].as_str().unwrap_or("")).map_err(|e| e.to_string());
    let (x, y) = (koord("x")?, koord("y")?);
    if x.len() != 32 || y.len() != 32 {
        return Err("ugyldig nøkkel i jwks".into());
    }
    let mut punkt = vec![4u8];
    punkt.extend(x);
    punkt.extend(y);
    let vk = VerifyingKey::from_sec1_bytes(&punkt).map_err(|e| e.to_string())?;
    let sig = Signature::from_slice(&URL_SAFE_NO_PAD.decode(signatur).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let signert = &id_token[..id_token.len() - signatur.len() - 1];
    vk.verify(signert.as_bytes(), &sig).map_err(|_| "signaturen på id_token stemmer ikke".to_string())?;

    let krav = les(nyttelast)?;
    let aud_ok = match &krav["aud"] {
        Value::String(a) => a == klient,
        Value::Array(a) => a.iter().any(|x| x.as_str() == Some(klient)),
        _ => false,
    };
    if krav["iss"].as_str() != Some(utsteder) || !aud_ok || krav["nonce"].as_str() != Some(nonce) || krav["exp"].as_i64().unwrap_or(0) <= naa {
        return Err("kravene i id_token stemmer ikke".into());
    }
    match &krav["sub"] {
        Value::String(s) if !s.is_empty() => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        _ => Err("id_token mangler sub".into()),
    }
}

impl Innlogging {
    pub fn fra_miljo() -> Arc<Innlogging> {
        let tilbake = miljo("OIDC_TILBAKE", "https://cadifai-solidcraft.kode15.app/oidc/tilbake");
        let url = reqwest::Url::parse(&tilbake).expect("OIDC_TILBAKE er ikke en gyldig adresse");
        Arc::new(Innlogging {
            utsteder: miljo("OIDC_UTSTEDER", "https://kontakter.kode15.app"),
            intern: miljo("OIDC_INTERN", "http://kontakter.rutr.kode15.app"),
            klient: miljo("OIDC_KLIENT", "cadifai-solidcraft"),
            hjem: format!("{}/", url.origin().ascii_serialization()),
            sikker: url.scheme() == "https",
            tilbake,
            rettighet: miljo("RETTIGHET", "cadifai-solidcraft:bruk"),
            http: reqwest::Client::builder().user_agent("cadifai-solidcraft").timeout(Duration::from_secs(10)).build().unwrap(),
            sjekk: Mutex::new(None),
            nokler: tokio::sync::RwLock::new(Vec::new()),
            ventende: Mutex::new(HashMap::new()),
            okter: Mutex::new(HashMap::new()),
        })
    }

    /// Adressen siden ligger på, uten skråstrek til slutt. Kall som
    /// endrer noe, må ha denne som `Origin`.
    pub fn opphav(&self) -> &str {
        self.hjem.trim_end_matches('/')
    }

    fn kakenavn(&self) -> &'static str {
        if self.sikker {
            "__Host-cadifai_solidcraft"
        } else {
            "cadifai_solidcraft"
        }
    }

    fn kake(&self, verdi: &str, alder: u64) -> String {
        let sikker = if self.sikker { " Secure;" } else { "" };
        format!("{}={verdi}; Path=/;{sikker} HttpOnly; SameSite=Lax; Max-Age={alder}", self.kakenavn())
    }

    /// `kode15_sjekk_sekunder` fra Kontakter. Oppsettet ligger bare på den
    /// offentlige adressen, ikke på ruten over Øst-Vest. Svarer den ikke,
    /// gjelder 300 sekunder, som er det Kontakter oppgir i dag.
    async fn sjekk_hvert(&self) -> Duration {
        if let Some(d) = *self.sjekk.lock().unwrap() {
            return d;
        }
        let url = format!("{}/.well-known/openid-configuration", self.utsteder);
        let d = match self.http.get(url).send().await {
            Ok(s) if s.status().is_success() => s.json::<Value>().await.ok().filter(|d| d["issuer"].as_str() == Some(self.utsteder.as_str())),
            _ => None,
        };
        let sek = d.as_ref().and_then(|d| d["kode15_sjekk_sekunder"].as_u64());
        let varighet = Duration::from_secs(sek.unwrap_or(300).clamp(10, 3600));
        if sek.is_some() {
            *self.sjekk.lock().unwrap() = Some(varighet);
        }
        varighet
    }

    async fn nokler(&self, ny: bool) -> Result<Vec<Value>, String> {
        if !ny {
            let n = self.nokler.read().await;
            if !n.is_empty() {
                return Ok(n.clone());
            }
        }
        let svar = self.http.get(format!("{}/oidc/jwks", self.intern)).send().await.map_err(|e| format!("jwks: {e}"))?;
        if !svar.status().is_success() {
            return Err(format!("jwks: HTTP {}", svar.status()));
        }
        let d: Value = svar.json().await.map_err(|e| format!("jwks: {e}"))?;
        let liste = d["keys"].as_array().cloned().unwrap_or_default();
        *self.nokler.write().await = liste.clone();
        Ok(liste)
    }

    /// Spør Kontakter hvem tokenet tilhører. `None` når tokenet ikke
    /// lenger gjelder (utlogget, sperret eller utløpt).
    async fn spor_kontakter(&self, tilgang: &str) -> Result<Option<Person>, String> {
        let svar = self.http.get(format!("{}/oidc/userinfo", self.intern)).bearer_auth(tilgang).send().await.map_err(|e| e.to_string())?;
        if svar.status() == StatusCode::UNAUTHORIZED {
            return Ok(None);
        }
        if !svar.status().is_success() {
            return Err(format!("userinfo: HTTP {}", svar.status()));
        }
        let info: Value = svar.json().await.map_err(|e| e.to_string())?;
        Ok(person_fra_userinfo(&info, &self.rettighet, chrono::Utc::now()))
    }

    fn okt_fra(&self, h: &HeaderMap) -> Option<String> {
        let navn = self.kakenavn();
        h.get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'))
            .filter_map(|del| del.trim().split_once('='))
            .find(|(n, _)| *n == navn)
            .map(|(_, verdi)| verdi.to_string())
            .filter(|v| !v.is_empty())
    }

    /// Setter firmaet personen har valgt, når hen fortsatt er knyttet til det.
    fn med_valgt_firma(mut p: Person, valgt: Option<i64>) -> Person {
        if let Some(f) = valgt.and_then(|id| p.firmaer.iter().find(|f| f.id == id)) {
            p.firma = Some(f.clone());
        }
        p
    }

    /// Personen bak økten, og hvor mange sekunder økten har igjen. Svaret
    /// fra Kontakter gjenbrukes i `kode15_sjekk_sekunder`. Svarer ikke
    /// Kontakter når det må spørres, avsluttes økten.
    pub async fn person(&self, h: &HeaderMap) -> Option<(Person, u64)> {
        let id = self.okt_fra(h)?;
        let (tilgang, person, valgt, sjekket, utloper) = {
            let mut okter = self.okter.lock().unwrap();
            let naa = Instant::now();
            okter.retain(|_, o| o.utloper > naa);
            let o = okter.get(&id)?;
            (o.tilgang.clone(), o.person.clone(), o.valgt_firma, o.sjekket, o.utloper)
        };
        let igjen = utloper.saturating_duration_since(Instant::now()).as_secs();
        if sjekket.elapsed() < self.sjekk_hvert().await {
            return Some((person, igjen));
        }
        let svar = self.spor_kontakter(&tilgang).await;
        let mut okter = self.okter.lock().unwrap();
        match svar {
            Ok(Some(p)) if p.id == person.id => {
                let p = Self::med_valgt_firma(p, valgt);
                if let Some(okt) = okter.get_mut(&id) {
                    okt.person = p.clone();
                    okt.sjekket = Instant::now();
                }
                Some((p, igjen))
            }
            other => {
                if let Err(feil) = other {
                    eprintln!("Innlogging: Kontakter svarte ikke da {} ble sjekket: {feil}", person.navn);
                }
                okter.remove(&id);
                None
            }
        }
    }

    /// Velger firmaet personen arbeider for. `false` når personen ikke er
    /// knyttet til firmaet.
    pub fn velg_firma(&self, h: &HeaderMap, firma: i64) -> bool {
        let Some(id) = self.okt_fra(h) else { return false };
        let mut okter = self.okter.lock().unwrap();
        let Some(okt) = okter.get_mut(&id) else { return false };
        let Some(f) = okt.person.firmaer.iter().find(|f| f.id == firma).cloned() else { return false };
        okt.person.firma = Some(f);
        okt.valgt_firma = Some(firma);
        true
    }

    fn start(&self, til: String, stille: Stille) -> Response {
        let (state, nonce, verifier) = (tilfeldig(), tilfeldig(), tilfeldig());
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        {
            let mut v = self.ventende.lock().unwrap();
            v.retain(|_, x| x.laget.elapsed() < VENTETID);
            if v.len() >= MAKS_VENTENDE {
                return side(StatusCode::SERVICE_UNAVAILABLE, "For mange innlogginger pågår akkurat nå. Prøv igjen om noen minutter.", None);
            }
            v.insert(state.clone(), Ventende { verifier, nonce: nonce.clone(), til, stille, laget: Instant::now() });
        }
        let mut param = vec![
            ("response_type", "code"),
            ("client_id", self.klient.as_str()),
            ("redirect_uri", self.tilbake.as_str()),
            ("scope", "openid profile"),
            ("state", state.as_str()),
            ("nonce", nonce.as_str()),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
        ];
        if stille != Stille::Nei {
            param.push(("prompt", "none"));
        }
        let url = reqwest::Url::parse_with_params(&format!("{}/oidc/authorize", self.utsteder), &param).unwrap();
        Redirect::to(url.as_str()).into_response()
    }

    async fn fullfor(&self, kode: &str, v: &Ventende, forrige: Option<String>) -> Result<(String, Person), String> {
        let svar = self
            .http
            .post(format!("{}/oidc/token", self.intern))
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", kode),
                ("redirect_uri", self.tilbake.as_str()),
                ("client_id", self.klient.as_str()),
                ("code_verifier", v.verifier.as_str()),
            ])
            .send()
            .await
            .map_err(|e| format!("token: {e}"))?;
        let status = svar.status();
        let token: Value = svar.json().await.map_err(|e| format!("token: HTTP {status}: {e}"))?;
        if !status.is_success() {
            return Err(format!("token: HTTP {status}: {}", token["error"]));
        }
        let tilgang = token["access_token"].as_str().ok_or("token: mangler access_token")?;
        let varighet = token["expires_in"].as_u64().unwrap_or(3600).clamp(60, 3600);
        let id_token = token["id_token"].as_str().ok_or("token: mangler id_token")?;
        let sjekk = |n: &[Value]| sjekk_id_token(id_token, n, &self.utsteder, &self.klient, &v.nonce, naa_unix());
        // En ny nøkkel hos Kontakter: hent nøklene på nytt én gang.
        let sub = match sjekk(&self.nokler(false).await?) {
            Ok(s) => s,
            Err(_) => sjekk(&self.nokler(true).await?)?,
        };
        let person = self.spor_kontakter(tilgang).await?.ok_or("userinfo avviste tokenet")?;
        if person.id != sub {
            return Err("sub stemmer ikke mellom id_token og userinfo".into());
        }
        let okt = tilfeldig();
        let mut okter = self.okter.lock().unwrap();
        let naa = Instant::now();
        okter.retain(|_, o| o.utloper > naa);
        if okter.len() >= MAKS_OKTER {
            return Err("for mange økter".into());
        }
        // Fornyelsen: firmaet personen hadde valgt, følger med, og den
        // gamle økten avsluttes.
        let valgt = forrige.and_then(|f| okter.remove(&f)).filter(|o| o.person.id == person.id).and_then(|o| o.valgt_firma);
        let person = Self::med_valgt_firma(person, valgt);
        okter.insert(okt.clone(), Okt { tilgang: tilgang.to_string(), person: person.clone(), valgt_firma: valgt, utloper: naa + Duration::from_secs(varighet), sjekket: naa });
        Ok((okt, person))
    }
}

fn tekst_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// En kort side i Cadify-profilen, for det som skjer før flaten er lastet.
pub fn side(status: StatusCode, tekst: &str, knapp: Option<(&str, &str)>) -> Response {
    let knapp = knapp.map(|(href, navn)| format!("<p><a class=\"knapp\" href=\"{href}\">{navn}</a></p>")).unwrap_or_default();
    let html = format!(
        "<!doctype html><html lang=\"nb\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>Cadifai</title><style>\
         body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#F4F5F7;color:#3E4958;font:15px/1.6 system-ui,sans-serif}}\
         main{{max-width:30rem;padding:2rem;background:#fff;border:1px solid #DBDBDB;border-radius:4px}}\
         h1{{font:700 1.4rem Montserrat,system-ui,sans-serif;margin:0 0 1rem;color:#00102E}}\
         .knapp{{display:inline-block;padding:12px 26px;border-radius:4px;background:#F05025;color:#fff;text-decoration:none;\
         font:700 13px Montserrat,system-ui,sans-serif;letter-spacing:.4px;text-transform:uppercase}}\
         </style><main><h1>Cadifai</h1><p>{}</p>{knapp}</main></html>",
        tekst_html(tekst)
    );
    (status, [(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], html).into_response()
}

fn er_side(h: &HeaderMap) -> bool {
    match h.get("sec-fetch-mode").and_then(|v| v.to_str().ok()) {
        Some(m) => m == "navigate",
        None => h.get(header::ACCEPT).and_then(|v| v.to_str().ok()).is_some_and(|a| a.contains("text/html")),
    }
}

fn i_ramme(h: &HeaderMap) -> bool {
    h.get("sec-fetch-dest").and_then(|v| v.to_str().ok()).is_some_and(|d| d == "iframe" || d == "frame")
}

/// Rammen med editoren har mistet økten. Den sier fra til siden rundt,
/// som ber personen logge inn på nytt uten å miste designet.
fn ramme_uten_okt(status: StatusCode) -> Response {
    let html = "<!doctype html><meta charset=\"utf-8\"><script>try{parent.postMessage({cadifaiOkt:false},location.origin)}catch(e){}</script>";
    (status, [(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], html).into_response()
}

/// Svaret til den som ikke har en økt. En side sendes gjennom
/// innloggingen. `fetch` kan ikke følge den og får 401: flaten fornyer
/// da økten uten å laste siden på nytt.
pub fn uten_okt(app: &App, h: &HeaderMap, sti_og_sporring: &str) -> Response {
    if i_ramme(h) {
        return ramme_uten_okt(StatusCode::UNAUTHORIZED);
    }
    if er_side(h) {
        return app.inn.start(trygg_sti(Some(sti_og_sporring.to_string())), Stille::Forst);
    }
    (StatusCode::UNAUTHORIZED, [(header::CACHE_CONTROL, "no-store")], Json(json!({ "feil": "Du er ikke logget inn.", "logg_inn": true }))).into_response()
}

/// Logget inn i Kontakter, men uten rettigheten.
pub fn uten_tilgang(h: &HeaderMap, p: &Person) -> Response {
    if er_side(h) && !i_ramme(h) {
        let hvem = if p.navn.is_empty() { "Du".to_string() } else { p.navn.clone() };
        return side(
            StatusCode::FORBIDDEN,
            &format!("{hvem} er logget inn i Kontakter, men har ikke tilgang til Cadifai 3D-CAD. Be administratoren i firmaet ditt om tilgang."),
            Some(("/oidc/logg-ut", "Logg ut")),
        );
    }
    (StatusCode::FORBIDDEN, Json(json!({ "feil": "Du har ikke tilgang til Cadifai 3D-CAD." }))).into_response()
}

#[derive(Deserialize)]
pub struct LoggInn {
    til: Option<String>,
    stille: Option<String>,
}

/// `GET /oidc/logg-inn?til=/sti`: sender nettleseren til Kontakter. Med
/// `stille=1` bare uten å vise noe (fornyelsen i den skjulte rammen).
pub async fn logg_inn(State(app): State<Arc<App>>, Query(q): Query<LoggInn>) -> Response {
    if q.stille.as_deref() == Some("1") {
        return app.inn.start("/oidc/fornyet".into(), Stille::Bare);
    }
    let til = if q.til.as_deref() == Some("/oidc/ferdig") { "/oidc/ferdig".to_string() } else { trygg_sti(q.til) };
    app.inn.start(til, Stille::Forst)
}

#[derive(Deserialize)]
pub struct Tilbake {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
    iss: Option<String>,
}

/// `GET /oidc/tilbake`: Kontakter sender nettleseren hit med koden.
pub async fn tilbake(State(app): State<Arc<App>>, h: HeaderMap, Query(q): Query<Tilbake>) -> Response {
    let inn = &app.inn;
    let igjen = Some(("/oidc/logg-inn", "Logg inn"));
    let Some(v) = q.state.as_ref().and_then(|s| inn.ventende.lock().unwrap().remove(s)) else {
        return side(StatusCode::BAD_REQUEST, "Innloggingen er utløpt.", igjen);
    };
    if v.laget.elapsed() > VENTETID {
        return side(StatusCode::BAD_REQUEST, "Innloggingen er utløpt.", igjen);
    }
    if q.iss.as_ref().is_some_and(|i| *i != inn.utsteder) {
        return side(StatusCode::BAD_REQUEST, "Svaret kom ikke fra Kontakter.", igjen);
    }
    if let Some(feil) = q.error {
        let ma_logge_inn = matches!(feil.as_str(), "login_required" | "interaction_required" | "consent_required" | "account_selection_required");
        return match (v.stille, ma_logge_inn) {
            (Stille::Forst, true) => inn.start(v.til, Stille::Nei),
            (Stille::Bare, _) => Redirect::to("/oidc/fornyet?ok=0").into_response(),
            _ => {
                eprintln!("Innlogging: Kontakter svarte {feil}");
                side(StatusCode::FORBIDDEN, "Innloggingen ble avbrutt.", igjen)
            }
        };
    }
    let Some(kode) = q.code else {
        return side(StatusCode::BAD_REQUEST, "Kontakter sendte ingen kode.", igjen);
    };
    match inn.fullfor(&kode, &v, inn.okt_fra(&h)).await {
        Ok((okt, person)) => {
            if v.stille != Stille::Bare {
                eprintln!("Innlogging: {} ({}) er logget inn{}.", person.navn, person.id, if person.kan_bruke { "" } else { ", uten tilgang" });
            }
            ([(header::SET_COOKIE, inn.kake(&okt, KAKE_ALDER))], Redirect::to(&v.til)).into_response()
        }
        Err(feil) => {
            eprintln!("Innlogging: {feil}");
            if v.stille == Stille::Bare {
                return Redirect::to("/oidc/fornyet?ok=0").into_response();
            }
            side(StatusCode::BAD_GATEWAY, "Innloggingen kunne ikke fullføres. Prøv igjen.", igjen)
        }
    }
}

/// Slutten på fornyelsen i den skjulte rammen: sier fra til flaten.
pub async fn fornyet(Query(q): Query<HashMap<String, String>>) -> Response {
    let ok = q.get("ok").map(|v| v != "0").unwrap_or(true);
    let html = format!("<!doctype html><meta charset=\"utf-8\"><script>parent.postMessage({{cadifaiFornyet:{ok}}},location.origin)</script>");
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], html).into_response()
}

/// Slutten på en innlogging i egen fane, når økten gikk ut mens et
/// design var åpent. Fanen med designet oppdager selv at økten er tilbake.
pub async fn ferdig() -> Response {
    let html = "<!doctype html><html lang=\"nb\"><meta charset=\"utf-8\"><title>Cadifai</title>\
        <body style=\"margin:0;min-height:100vh;display:grid;place-items:center;background:#F4F5F7;color:#3E4958;font:15px/1.6 system-ui,sans-serif\">\
        <p>Du er logget inn. Denne fanen kan lukkes.</p><script>setTimeout(()=>window.close(),800)</script>";
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], html).into_response()
}

/// `GET /oidc/logg-ut`: avslutter økten her og logger ut av Kontakter,
/// som sender personen tilbake til forsiden.
pub async fn logg_ut(State(app): State<Arc<App>>, h: HeaderMap) -> Response {
    let inn = &app.inn;
    if let Some(id) = inn.okt_fra(&h) {
        if let Some(okt) = inn.okter.lock().unwrap().remove(&id) {
            eprintln!("Innlogging: {} ({}) logget ut.", okt.person.navn, okt.person.id);
        }
    }
    let url = reqwest::Url::parse_with_params(&format!("{}/oidc/logout", inn.utsteder), &[("client_id", inn.klient.as_str()), ("post_logout_redirect_uri", inn.hjem.as_str())]).unwrap();
    ([(header::SET_COOKIE, inn.kake("", 0))], Redirect::to(url.as_str())).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naa() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-12-28T09:00:00Z").unwrap().with_timezone(&chrono::Utc)
    }

    const R: &str = "cadifai-solidcraft:bruk";

    fn info(rettigheter: &[(&str, Option<&str>)]) -> Value {
        json!({ "sub": "12", "name": "Kari Fjord", "email": "k@x.no", "phone_number": "+47",
            "firmaer": [ { "id": 3, "navn": "Fjordlys Design AS", "roller": [] }, { "id": 7, "navn": "Annet AS", "roller": [] } ],
            "rettigheter": rettigheter.iter().map(|(r, t)| json!({ "rettighet": r, "gyldig_til": t })).collect::<Vec<_>>() })
    }

    #[test]
    fn rettigheten_og_firmaene_leses() {
        let p = person_fra_userinfo(&info(&[(R, None)]), R, naa()).unwrap();
        assert_eq!(p.id, "12");
        assert_eq!(p.navn, "Kari Fjord");
        assert!(p.kan_bruke);
        assert_eq!(p.firmaer.len(), 2);
        assert_eq!(p.firma, Some(Firma { id: 3, navn: "Fjordlys Design AS".into() }));
    }

    #[test]
    fn andre_rettigheter_gir_ingen_adgang() {
        let p = person_fra_userinfo(&info(&[("kontakter:alt", None)]), R, naa()).unwrap();
        assert!(!p.kan_bruke);
    }

    #[test]
    fn sluttid_handheves() {
        let med = |til: &str| person_fra_userinfo(&info(&[(R, Some(til))]), R, naa()).unwrap().kan_bruke;
        assert!(med("2026-12-28T10:00:00Z"));
        assert!(!med("2026-12-28T08:59:59Z"));
        assert!(!med("i morgen"));
    }

    #[test]
    fn uten_firma_er_det_ingen_kunde() {
        let p = person_fra_userinfo(&json!({ "sub": 4, "name": "Ola", "rettigheter": [] }), R, naa()).unwrap();
        assert_eq!(p.id, "4");
        assert!(p.firma.is_none() && p.firmaer.is_empty());
    }

    #[test]
    fn svar_uten_person_avvises() {
        assert!(person_fra_userinfo(&json!({ "rettigheter": [] }), R, naa()).is_none());
        assert!(person_fra_userinfo(&json!({ "sub": "" }), R, naa()).is_none());
    }

    #[test]
    fn valgt_firma_gjelder_bare_egne_firmaer() {
        let p = person_fra_userinfo(&info(&[(R, None)]), R, naa()).unwrap();
        assert_eq!(Innlogging::med_valgt_firma(p.clone(), Some(7)).firma.unwrap().id, 7);
        assert_eq!(Innlogging::med_valgt_firma(p.clone(), Some(99)).firma.unwrap().id, 3);
        assert_eq!(Innlogging::med_valgt_firma(p, None).firma.unwrap().id, 3);
    }

    #[test]
    fn bare_egne_stier_etter_innlogging() {
        assert_eq!(trygg_sti(Some("/#/p/4".into())), "/#/p/4");
        assert_eq!(trygg_sti(Some("//ond.example".into())), "/");
        assert_eq!(trygg_sti(Some("https://ond.example".into())), "/");
        assert_eq!(trygg_sti(Some("/\\ond.example".into())), "/");
        assert_eq!(trygg_sti(Some("/oidc/logg-ut".into())), "/");
        assert_eq!(trygg_sti(None), "/");
    }

    #[test]
    fn signaturen_paa_id_token() {
        use p256::ecdsa::{signature::Signer, Signature, SigningKey};
        let sk = SigningKey::from_slice(&[7u8; 32]).unwrap();
        let punkt = sk.verifying_key().to_encoded_point(false);
        let jwk = json!({ "kty": "EC", "crv": "P-256", "kid": "k1",
            "x": URL_SAFE_NO_PAD.encode(punkt.x().unwrap()), "y": URL_SAFE_NO_PAD.encode(punkt.y().unwrap()) });
        let lag = |krav: Value| {
            let inn = format!("{}.{}", URL_SAFE_NO_PAD.encode(json!({ "alg": "ES256", "kid": "k1" }).to_string()), URL_SAFE_NO_PAD.encode(krav.to_string()));
            let sig: Signature = sk.sign(inn.as_bytes());
            format!("{inn}.{}", URL_SAFE_NO_PAD.encode(sig.to_bytes()))
        };
        let krav = json!({ "iss": "https://k", "aud": "cadifai-solidcraft", "nonce": "n", "exp": 2000, "sub": "12" });
        let t = lag(krav.clone());
        assert_eq!(sjekk_id_token(&t, &[jwk.clone()], "https://k", "cadifai-solidcraft", "n", 1000).unwrap(), "12");
        assert!(sjekk_id_token(&t, &[jwk.clone()], "https://k", "cadifai-solidcraft", "annen", 1000).is_err());
        assert!(sjekk_id_token(&t, &[jwk.clone()], "https://k", "cadifai-solidcraft", "n", 3000).is_err());
        assert!(sjekk_id_token(&t, &[jwk.clone()], "https://k", "annen-klient", "n", 1000).is_err());
        // Endret nyttelast med den gamle signaturen.
        let mut deler: Vec<String> = t.split('.').map(String::from).collect();
        deler[1] = URL_SAFE_NO_PAD.encode(json!({ "iss": "https://k", "aud": "cadifai-solidcraft", "nonce": "n", "exp": 2000, "sub": "1" }).to_string());
        assert!(sjekk_id_token(&deler.join("."), &[jwk], "https://k", "cadifai-solidcraft", "n", 1000).is_err());
    }
}
