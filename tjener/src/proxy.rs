//! Sender `/ide/` videre til code-serveren til kontakten, og kallene fra
//! Zoo Code videre til Opper.
//!
//! Veien til Opper (`/intern/opper/<merke>/…`) legger på nøkkelen, som
//! aldri står i en fil en økt kan lese. Den slipper bare gjennom
//! modellene i fasiten, holder taket per firma per måned, og skriver en
//! rad i `forbruk` for hvert kall, også når samtalen avbrytes.

use std::{sync::Arc, time::Instant};

use axum::{
    body::Body,
    extract::{Extension, Path, Request, State},
    http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
    Json,
};
use futures_util::StreamExt;
use hyper_util::rt::TokioIo;
use serde_json::{json, Value};

use crate::{db, innlogging::Person, okt::Okt, samtaler, App};

/// Et kall til Opper har hele samtalen med bilder.
const MAKS_KALL: usize = 32 * 1024 * 1024;

/// Overskrifter som gjelder ett ledd og ikke sendes videre.
fn ett_ledd(navn: &HeaderName) -> bool {
    matches!(navn.as_str(), "connection" | "keep-alive" | "proxy-authenticate" | "proxy-authorization" | "te" | "trailer" | "transfer-encoding" | "upgrade")
}

/// Siden som vises til code-server svarer. Den laster seg selv på nytt.
fn starter() -> Response {
    (
        StatusCode::BAD_GATEWAY,
        [(header::CACHE_CONTROL, "no-store")],
        Html("<!doctype html><html lang=\"nb\"><meta charset=\"utf-8\"><meta http-equiv=\"refresh\" content=\"1\"><body style=\"font:15px/1.6 system-ui,sans-serif;color:#3E4958;background:#F4F5F7;padding:2rem\">Samtalen starter …</body></html>"),
    )
        .into_response()
}

/// `/ide/…`: kontaktens egen code-server, funnet med innloggingen og
/// aldri med noe i forespørselen.
pub async fn ide(State(app): State<Arc<App>>, Extension(p): Extension<Person>, foresporsel: Request) -> Response {
    let sti = foresporsel.uri().path().strip_prefix("/ide").unwrap_or("/");
    let sporring = foresporsel.uri().query().map(|q| format!("?{q}")).unwrap_or_default();
    if sti.is_empty() {
        return Redirect::temporary(&format!("/ide/{sporring}")).into_response();
    }
    let maal = format!("{sti}{sporring}");
    let Some(okt) = app.okter.til(&p) else { return starter() };
    match videre(&okt, foresporsel, &maal).await {
        Ok(svar) => svar,
        Err(_) => starter(),
    }
}

/// Informasjonskapslene uten vår egen: økten trenger ikke innloggingen.
fn uten_innlogging(verdi: &HeaderValue) -> Option<HeaderValue> {
    let igjen: Vec<&str> = verdi.to_str().ok()?.split(';').map(str::trim).filter(|k| !k.split('=').next().unwrap_or("").contains("cadifai_solidcraft")).collect();
    if igjen.is_empty() {
        return None;
    }
    HeaderValue::from_str(&igjen.join("; ")).ok()
}

async fn videre(okt: &Okt, mut inn: Request, maal: &str) -> anyhow::Result<Response> {
    let sokkel = okt.koble().await?;
    let (mut send, kobling) = hyper::client::conn::http1::handshake(TokioIo::new(sokkel)).await?;
    tokio::spawn(async move {
        let _ = kobling.with_upgrades().await;
    });
    let oppgradering = inn.headers().get(header::UPGRADE).is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"websocket"));
    let fra_nettleser = oppgradering.then(|| hyper::upgrade::on(&mut inn));

    let (deler, kropp) = inn.into_parts();
    let mut ut = hyper::Request::builder().method(deler.method).uri(maal);
    for (navn, verdi) in &deler.headers {
        if navn == header::COOKIE {
            if let Some(v) = uten_innlogging(verdi) {
                ut = ut.header(navn, v);
            }
        } else if oppgradering || !ett_ledd(navn) {
            ut = ut.header(navn, verdi);
        }
    }
    let mut svar = send.send_request(ut.body(kropp)?).await?;

    if svar.status() == StatusCode::SWITCHING_PROTOCOLS {
        if let Some(fra_nettleser) = fra_nettleser {
            let fra_okt = hyper::upgrade::on(&mut svar);
            tokio::spawn(async move {
                if let (Ok(a), Ok(b)) = tokio::join!(fra_nettleser, fra_okt) {
                    let _ = tokio::io::copy_bidirectional(&mut TokioIo::new(a), &mut TokioIo::new(b)).await;
                }
            });
        }
        let (deler, _) = svar.into_parts();
        return Ok(Response::from_parts(deler, Body::empty()));
    }
    let (mut deler, kropp) = svar.into_parts();
    let bort: Vec<HeaderName> = deler.headers.keys().filter(|n| ett_ledd(n)).cloned().collect();
    for n in bort {
        deler.headers.remove(n);
    }
    // En økt kan ikke sette informasjonskapselen til innloggingen.
    let kaker: Vec<HeaderValue> = deler.headers.get_all(header::SET_COOKIE).iter().filter(|v| !String::from_utf8_lossy(v.as_bytes()).contains("cadifai_solidcraft")).cloned().collect();
    deler.headers.remove(header::SET_COOKIE);
    for k in kaker {
        deler.headers.append(header::SET_COOKIE, k);
    }
    Ok(Response::from_parts(deler, Body::new(kropp)))
}

fn feil(status: StatusCode, tekst: &str) -> Response {
    (status, Json(json!({ "error": { "message": tekst, "type": "cadifai" } }))).into_response()
}

/// Det et kall brukte, lest av svaret mens det strømmer forbi.
#[derive(Default)]
struct Maaler {
    rest: Vec<u8>,
    inn: Option<i64>,
    ut: Option<i64>,
    kostnad: Option<f64>,
    /// Bytes i svaret. Grunnlaget for et anslag når tallene ikke kom.
    bytes: usize,
}

impl Maaler {
    fn les(&mut self, v: &Value) {
        let b = &v["usage"];
        if let Some(n) = b["prompt_tokens"].as_i64() {
            self.inn = Some(n);
        }
        if let Some(n) = b["completion_tokens"].as_i64() {
            self.ut = Some(n);
        }
        let k = b["cost"].as_f64().or_else(|| v["cost"].as_f64()).or_else(|| v["cost"]["total"].as_f64());
        self.kostnad = k.or(self.kostnad);
    }

    fn bit(&mut self, bit: &[u8]) {
        self.bytes += bit.len();
        self.rest.extend_from_slice(bit);
        while let Some(i) = self.rest.iter().position(|b| *b == b'\n') {
            let linje: Vec<u8> = self.rest.drain(..=i).collect();
            self.linje(&linje);
        }
    }

    fn linje(&mut self, linje: &[u8]) {
        let linje = linje.trim_ascii();
        let data = linje.strip_prefix(b"data:").unwrap_or(linje);
        if let Ok(v) = serde_json::from_slice::<Value>(data.trim_ascii()) {
            self.les(&v);
        }
    }

    fn ferdig(&mut self) {
        let rest = std::mem::take(&mut self.rest);
        self.linje(&rest);
    }
}

/// Skriver raden i `forbruk` når kallet er over, uansett hvordan det
/// endte. Kunden kan avbryte midt i et svar, og da er tokenene brukt.
struct Rad {
    app: Arc<App>,
    okt: Arc<Okt>,
    prosjekt: Option<uuid::Uuid>,
    modell: String,
    start: Instant,
    sendt: usize,
    maaler: Maaler,
}

impl Drop for Rad {
    fn drop(&mut self) {
        self.maaler.ferdig();
        // Uten tall fra Opper: rundt fire tegn per token. I en strøm er
        // det meste innpakning, så svaret deles på mer.
        let inn = self.maaler.inn.unwrap_or((self.sendt / 4) as i64);
        let ut = self.maaler.ut.unwrap_or((self.maaler.bytes / 40) as i64);
        let (app, okt, modell, prosjekt, kostnad, ms) = (self.app.clone(), self.okt.clone(), std::mem::take(&mut self.modell), self.prosjekt, self.maaler.kostnad, self.start.elapsed().as_millis() as i64);
        tokio::spawn(async move {
            let samtale = samtaler::i_ruten(&okt);
            db::logg_forbruk(&app.db, okt.firma, prosjekt, None, samtale.as_deref(), &okt.kontakt, &okt.navn, &modell, inn, ut, kostnad, ms).await;
        });
    }
}

/// `POST /intern/opper/<merke>/chat/completions`
pub async fn opper(State(app): State<Arc<App>>, Path((merke, sti)): Path<(String, String)>, metode: Method, kropp: Body) -> Response {
    let Some(okt) = app.okter.med_merke(&merke) else {
        return feil(StatusCode::UNAUTHORIZED, "Samtalen er avsluttet. Last siden på nytt.");
    };
    if metode != Method::POST || sti != "chat/completions" {
        return feil(StatusCode::NOT_FOUND, "Bare chat/completions er åpen.");
    }
    let Some(nokkel) = app.o.opper_nokkel.as_deref() else {
        return feil(StatusCode::SERVICE_UNAVAILABLE, "Hugren er ikke koblet til Opper ennå.");
    };
    let Ok(raa) = axum::body::to_bytes(kropp, MAKS_KALL).await else {
        return feil(StatusCode::PAYLOAD_TOO_LARGE, "Samtalen er blitt for stor. Start en ny.");
    };
    let Ok(mut kall) = serde_json::from_slice::<Value>(&raa) else {
        return feil(StatusCode::BAD_REQUEST, "Kallet er ikke gyldig JSON.");
    };
    let modell = kall["model"].as_str().unwrap_or("").to_string();
    let Some(m) = app.fasit.modeller.get(&modell) else {
        return feil(StatusCode::FORBIDDEN, "Modellen er ikke i bruk i Cadifai 3D-CAD.");
    };
    match db::tokens_denne_maaneden(&app.db, okt.firma).await {
        Ok(n) if n < app.o.maks_tokens_maaned => {}
        // 403 og ikke 429: Zoo Code prøver 429 på nytt i det uendelige.
        Ok(_) => return feil(StatusCode::FORBIDDEN, "Firmaet har brukt opp månedens ramme for hugren."),
        Err(_) => return feil(StatusCode::SERVICE_UNAVAILABLE, "Forbruket kunne ikke leses, så kallet ble ikke sendt."),
    }
    // Lengden på svaret og tallene for forbruket styres herfra.
    for felt in ["max_tokens", "max_completion_tokens"] {
        if let Some(n) = kall[felt].as_u64() {
            kall[felt] = json!(n.min(m.maks_ut));
        }
    }
    if kall.get("max_tokens").is_none() && kall.get("max_completion_tokens").is_none() {
        kall["max_completion_tokens"] = json!(m.maks_ut);
    }
    kall["n"] = json!(1);
    if kall["stream"] == true {
        kall["stream_options"] = json!({ "include_usage": true });
    }
    let prosjekt = okt.prosjekt.lock().unwrap().as_ref().map(|p| p.id);
    let merker = format!("tjeneste:cadifai-solidcraft, firma:{}, prosjekt:{}", okt.firma, prosjekt.map(|p| p.to_string()).unwrap_or_else(|| "ingen".into()));
    let start = Instant::now();
    let svar = app.strom_http.post(format!("{}/chat/completions", app.o.opper_base)).bearer_auth(nokkel).header("X-Opper-Tags", merker).json(&kall).send().await;
    let svar = match svar {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Opper: {}", e.without_url());
            return feil(StatusCode::BAD_GATEWAY, "Fikk ikke kontakt med Opper.");
        }
    };
    let status = svar.status();
    let mut h = HeaderMap::new();
    for navn in [header::CONTENT_TYPE, header::RETRY_AFTER] {
        if let Some(v) = svar.headers().get(&navn) {
            h.insert(navn, v.clone());
        }
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if !status.is_success() {
        return (status, h, svar.text().await.unwrap_or_default()).into_response();
    }
    let kostnad = svar.headers().get("x-opper-cost").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse().ok());
    let mut rad = Rad { app: app.clone(), okt, prosjekt, modell, start, sendt: raa.len(), maaler: Maaler { kostnad, ..Default::default() } };
    let strom = svar.bytes_stream().map(move |bit| {
        if let Ok(b) = &bit {
            rad.maaler.bit(b);
        }
        bit
    });
    (status, h, Body::from_stream(strom)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forbruket_leses_fra_strommen() {
        let mut m = Maaler::default();
        // Delt midt i en linje, slik nettet gjør.
        m.bit(b"data: {\"choices\":[{\"delta\":{\"content\":\"hei\"}}]}\n\ndata: {\"choices\":[],\"usa");
        assert_eq!(m.inn, None);
        m.bit(b"ge\":{\"prompt_tokens\":120,\"completion_tokens\":7,\"cost\":0.01}}\n\ndata: [DONE]\n\n");
        m.ferdig();
        assert_eq!((m.inn, m.ut, m.kostnad), (Some(120), Some(7), Some(0.01)));
    }

    #[test]
    fn forbruket_leses_fra_et_helt_svar() {
        let mut m = Maaler::default();
        m.bit(b"{\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":2}}");
        m.ferdig();
        assert_eq!((m.inn, m.ut), (Some(5), Some(2)));
    }

    #[test]
    fn innloggingen_sendes_ikke_til_okten() {
        let v = |s: &str| uten_innlogging(&HeaderValue::from_str(s).unwrap()).map(|v| v.to_str().unwrap().to_string());
        assert_eq!(v("__Host-cadifai_solidcraft=hemmelig"), None);
        assert_eq!(v("a=1; __Host-cadifai_solidcraft=hemmelig; b=2").as_deref(), Some("a=1; b=2"));
    }
}
