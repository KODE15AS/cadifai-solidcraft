//! Broen fra verktøyene til editoren i den åpne fanen.
//!
//! Designet lever i nettleseren mens det redigeres. Et verktøy som leser
//! eller endrer det, legges derfor i en kø her. Fanen henter det
//! (`GET /api/bro/neste`, som venter til det kommer noe), utfører det mot
//! `window.solidcraft` og svarer (`POST /api/bro/svar`). Mønsteret er
//! `bro.rs` i `blogeditor`, med én bro per økt.
//!
//! Har kontakten flere faner, går kallene til den som sist ble brukt.

use std::{
    collections::{HashMap, VecDeque},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use axum::{
    extract::{Extension, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::{oneshot, Notify};
use uuid::Uuid;

use crate::{db, innlogging::Person, okt::Aapent, App};

/// Så lenge venter en fane på et kall før den spør på nytt.
const VENT: Duration = Duration::from_secs(20);
/// Har fanen ikke spurt på så lenge, er editoren ikke åpen.
const BORTE: Duration = Duration::from_secs(35);
/// Det lengste et kall får bruke i fanen.
const FRIST: Duration = Duration::from_secs(150);

struct Fane {
    spurt: Instant,
    brukt: Instant,
    prosjekt: Aapent,
}

#[derive(Default)]
struct Tilstand {
    ko: VecDeque<Value>,
    venter: HashMap<u64, oneshot::Sender<Svar>>,
    faner: HashMap<String, Fane>,
}

impl Tilstand {
    /// Fanen som sist ble brukt. Er to like, avgjør navnet.
    fn valgt(&mut self) -> Option<(&String, &Fane)> {
        self.faner.retain(|_, f| f.spurt.elapsed() < BORTE);
        self.faner.iter().max_by(|a, b| a.1.brukt.cmp(&b.1.brukt).then_with(|| a.0.cmp(b.0)))
    }
}

#[derive(Default)]
pub struct Bro {
    t: Mutex<Tilstand>,
    kommet: Notify,
    neste: AtomicU64,
}

#[derive(Deserialize)]
pub struct Sporring {
    /// Navnet fanen har gitt seg selv.
    fane: String,
    prosjekt: Uuid,
    /// Millisekunder siden noen brukte fanen.
    #[serde(default)]
    stille: u64,
}

#[derive(Deserialize)]
pub struct Svar {
    id: u64,
    ok: bool,
    #[serde(default)]
    svar: Value,
    #[serde(default)]
    feil: String,
}

impl Bro {
    /// Prosjektet i fanen kallene går til.
    pub fn aapent(&self) -> Option<Aapent> {
        self.t.lock().unwrap().valgt().map(|(_, f)| f.prosjekt.clone())
    }

    /// Ber fanen utføre et kall i `prosjekt`. `Err` er en melding til agenten.
    pub async fn spor(&self, prosjekt: Uuid, kall: Value) -> Result<Value, String> {
        let id = self.neste.fetch_add(1, Ordering::Relaxed) + 1;
        let (send, motta) = oneshot::channel();
        {
            let mut t = self.t.lock().unwrap();
            if t.valgt().is_none() {
                return Err("Editoren er ikke åpen i noen fane, så designet kan ikke leses eller endres nå. Be kunden åpne prosjektet.".into());
            }
            t.venter.insert(id, send);
            t.ko.push_back(json!({ "id": id, "prosjekt": prosjekt, "kall": kall }));
        }
        self.kommet.notify_waiters();
        let svar = tokio::time::timeout(FRIST, motta).await;
        let mut t = self.t.lock().unwrap();
        t.venter.remove(&id);
        match svar {
            Ok(Ok(s)) if s.ok => Ok(s.svar),
            Ok(Ok(s)) => Err(s.feil),
            _ => {
                // Hentet ingen kallet, skal det ikke utføres senere.
                let for_ = t.ko.len();
                t.ko.retain(|k| k["id"].as_u64() != Some(id));
                Err(if t.ko.len() < for_ {
                    "Editoren svarte ikke. Ingenting er gjort. Fanen kan være lukket eller i bakgrunnen.".into()
                } else {
                    "Editoren fikk kallet, men svarte ikke i tide. Les designet før du prøver igjen: endringen kan være gjort.".into()
                })
            }
        }
    }

    fn hent(&self, s: &Sporring, prosjekt: &Aapent, brukt: Instant) -> (bool, Option<Value>) {
        let mut t = self.t.lock().unwrap();
        t.faner.insert(s.fane.clone(), Fane { spurt: Instant::now(), brukt, prosjekt: prosjekt.clone() });
        let valgt = t.valgt().is_some_and(|(navn, _)| *navn == s.fane);
        // Et kall som gjelder et annet prosjekt enn det fanen viser, blir
        // liggende til fristen. Det skal ikke treffe feil design.
        let kall = if valgt { t.ko.iter().position(|k| k["prosjekt"] == json!(s.prosjekt)).and_then(|i| t.ko.remove(i)) } else { None };
        (valgt, kall)
    }
}

/// `GET /api/bro/neste`: fanen henter neste kall, eller får 204.
pub async fn neste(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Query(s): Query<Sporring>) -> Response {
    let Some(okt) = app.okter.til(&p) else {
        return (StatusCode::GONE, Json(json!({ "feil": "Samtalen er ikke startet." }))).into_response();
    };
    if s.fane.is_empty() || s.fane.len() > 64 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let prosjekt = match db::prosjekt(&app.db, okt.firma, s.prosjekt).await {
        Ok(Some(pr)) => Aapent { id: pr.id, navn: pr.navn },
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    okt.rort();
    let naa = Instant::now();
    let slutt = naa + VENT;
    let brukt = naa.checked_sub(Duration::from_millis(s.stille)).unwrap_or(naa);
    loop {
        // Meldes på før køen leses, så et kall som kommer imellom, ikke blir oversett.
        let kommet = okt.bro.kommet.notified();
        tokio::pin!(kommet);
        kommet.as_mut().enable();
        let (valgt, kall) = okt.bro.hent(&s, &prosjekt, brukt);
        if valgt {
            *okt.prosjekt.lock().unwrap() = Some(prosjekt.clone());
        }
        if let Some(k) = kall {
            return Json(k).into_response();
        }
        let igjen = slutt.saturating_duration_since(Instant::now());
        if igjen.is_zero() {
            return StatusCode::NO_CONTENT.into_response();
        }
        // En fane som ikke er valgt, ser etter hvert sekund: den valgte kan være lukket.
        let _ = tokio::time::timeout(if valgt { igjen } else { igjen.min(Duration::from_secs(1)) }, kommet).await;
    }
}

/// `POST /api/bro/svar`
pub async fn svar(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Json(s): Json<Svar>) -> Response {
    let Some(okt) = app.okter.til(&p) else { return StatusCode::GONE.into_response() };
    okt.rort();
    let venter = okt.bro.t.lock().unwrap().venter.remove(&s.id);
    match venter {
        Some(send) => {
            let _ = send.send(s);
            StatusCode::NO_CONTENT.into_response()
        }
        None => StatusCode::GONE.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fane(navn: &str, prosjekt: Uuid) -> Sporring {
        Sporring { fane: navn.into(), prosjekt, stille: 0 }
    }

    #[tokio::test]
    async fn kallet_gaar_til_fanen_som_sist_ble_brukt_og_bare_i_riktig_prosjekt() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let bro = Arc::new(Bro::default());
        assert!(bro.spor(a, json!({})).await.unwrap_err().contains("ikke åpen"));
        let (pa, pb) = (Aapent { id: a, navn: "A".into() }, Aapent { id: b, navn: "B".into() });
        let naa = Instant::now();
        bro.hent(&fane("en", a), &pa, naa - Duration::from_secs(5));
        bro.hent(&fane("to", b), &pb, naa);
        assert_eq!(bro.aapent().unwrap().id, b);
        let b2 = bro.clone();
        let kall = tokio::spawn(async move { b2.spor(a, json!({ "metode": "x" })).await });
        tokio::time::sleep(Duration::from_millis(50)).await;
        // Fanen «to» er valgt, men viser et annet prosjekt.
        assert!(bro.hent(&fane("to", b), &pb, naa).1.is_none());
        assert!(bro.hent(&fane("en", a), &pa, naa - Duration::from_secs(5)).1.is_none());
        let k = bro.hent(&fane("en", a), &pa, naa + Duration::from_secs(1)).1.unwrap();
        let send = bro.t.lock().unwrap().venter.remove(&k["id"].as_u64().unwrap()).unwrap();
        let _ = send.send(Svar { id: 1, ok: true, svar: json!(7), feil: String::new() });
        assert_eq!(kall.await.unwrap().unwrap(), json!(7));
    }
}
