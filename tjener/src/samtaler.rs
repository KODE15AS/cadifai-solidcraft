//! Samtalene med agentene: registeret i Postgres, og innsynet for firmaet.
//!
//! Zoo Code lagrer hver samtale og hver deloppgave som en mappe under
//! `tasks/` i lageret til kontakten, med `history_item.json` (tittel,
//! modus, forelder) og `ui_messages.json` (det som ble sagt). En samtale
//! er her roten med alle deloppgavene.
//!
//! Registeret sier hvilket prosjekt samtalen gjelder. Det settes første
//! gang samtalen ses, og endres ikke. Alle i firmaet kan lese samtalene
//! som gjelder et prosjekt (beslutning E6). Bare kontakten selv kan
//! fortsette eller slette dem, og det går gjennom Zoo Code.
//!
//! Filene eies av kontakten og regnes som usikre: de leses med
//! `okt::les_eid`, som krever at kontakten selv eier dem.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use axum::{
    extract::{Extension, Path as Sti, State},
    http::StatusCode,
    Json,
};
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    api::{Feil, Svar},
    db, forelder,
    innlogging::Person,
    okt::{les_eid, Aapent, Fasit, Okt},
    App,
};

const MAKS_HODE: u64 = 1024 * 1024;
const MAKS_MELDINGER: u64 = 64 * 1024 * 1024;
/// Flere mapper enn dette leses ikke. Kontakten kan lage så mange hen vil.
const MAKS_MAPPER: usize = 5000;
const MAKS_TEKST: usize = 20_000;

/// Én samtale eller deloppgave i lageret.
struct Del {
    id: String,
    opp: Option<String>,
    sist: i64,
    modus: String,
    tittel: String,
    mappe: PathBuf,
}

fn kutt(t: &str, maks: usize) -> String {
    if t.chars().count() <= maks {
        t.to_string()
    } else {
        format!("{} …", t.chars().take(maks).collect::<String>().trim_end())
    }
}

/// Id-en blir et mappenavn og en del av en adresse.
fn gyldig_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 80 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn les_del(mappe: PathBuf, uid: u32) -> Option<Del> {
    let id = mappe.file_name()?.to_str().filter(|i| gyldig_id(i))?.to_string();
    let v: Value = serde_json::from_slice(&les_eid(&mappe.join("history_item.json"), uid, MAKS_HODE).ok()?).ok()?;
    let s = |felt: &str| v[felt].as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    let oppdrag = s("task").unwrap_or_default();
    let linje = oppdrag.lines().find(|l| !l.trim().is_empty()).unwrap_or("Uten tittel").trim();
    Some(Del {
        opp: s("rootTaskId").or_else(|| s("parentTaskId")).filter(|o| *o != id),
        sist: v["ts"].as_i64().unwrap_or(0),
        modus: s("mode").unwrap_or_default(),
        tittel: kutt(&s("title").or_else(|| s("autoTitle")).unwrap_or_else(|| linje.to_string()), 120),
        id,
        mappe,
    })
}

struct Lager(HashMap<String, Del>);

impl Lager {
    fn les(lager: &Path, uid: u32) -> Lager {
        let Ok(poster) = std::fs::read_dir(lager.join("tasks")) else { return Lager(HashMap::new()) };
        Lager(poster.flatten().take(MAKS_MAPPER).filter_map(|p| les_del(p.path(), uid)).map(|d| (d.id.clone(), d)).collect())
    }

    fn rot<'a>(&'a self, id: &'a str) -> &'a str {
        let mut denne = id;
        // Taket stopper en ring av foreldre.
        for _ in 0..50 {
            match self.0.get(denne).and_then(|d| d.opp.as_deref()).filter(|o| self.0.contains_key(*o)) {
                Some(o) => denne = o,
                None => break,
            }
        }
        denne
    }

    /// Roten og deloppgavene under den.
    fn tre(&self, rot: &str) -> Vec<&Del> {
        let mut ut: Vec<&Del> = self.0.values().filter(|d| self.rot(&d.id) == rot).collect();
        ut.sort_by_key(|d| (d.id != rot, d.sist));
        ut
    }
}

fn tid(ms: i64) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(ms).filter(|t| *t <= Utc::now()).unwrap_or_else(Utc::now)
}

/// Roten til en samtale eller deloppgave, lest rett fra lageret.
fn rot_i(lager: &Path, id: String, uid: u32) -> String {
    let hent = |id: &str| les_del(lager.join("tasks").join(id), uid);
    let mut denne = id;
    for _ in 0..50 {
        match hent(&denne).and_then(|d| d.opp).filter(|o| gyldig_id(o) && hent(o).is_some()) {
            Some(o) => denne = o,
            None => break,
        }
    }
    denne
}

/// Samtalen som står i ruten, slik utvidelsen har meldt den. Er det en
/// deloppgave, er svaret samtalen den hører til.
pub fn i_ruten(okt: &Okt) -> Option<String> {
    let v: Value = serde_json::from_slice(&okt.les(&okt.mapper.bro.join("samtale.json"), 4096).ok()?).ok()?;
    let id = v["id"].as_str().filter(|i| gyldig_id(i))?;
    Some(rot_i(&okt.mapper.lager, id.to_string(), okt.uid))
}

/// Fører samtalene til en økt inn i registeret.
pub async fn registrer(app: &App, okt: &Arc<Okt>) -> anyhow::Result<()> {
    let o = okt.clone();
    let rotter = tokio::task::spawn_blocking(move || {
        let l = Lager::les(&o.mapper.lager, o.uid);
        l.0.values()
            .filter(|d| l.rot(&d.id) == d.id)
            .map(|d| (d.id.clone(), d.tittel.clone(), l.tre(&d.id).iter().map(|x| x.sist).max().unwrap_or(d.sist)))
            .collect::<Vec<_>>()
    })
    .await?;
    let prosjekt = okt.prosjekt.lock().unwrap().as_ref().map(|p| p.id);
    for (id, tittel, sist) in rotter {
        db::samtale_sett(&app.db, &id, okt.firma, &okt.kontakt, &okt.navn, prosjekt, &tittel, tid(sist)).await?;
    }
    Ok(())
}

/// Hører samtalen i ruten til prosjektet i fanen? En ny samtale får
/// prosjektet her. Uten denne kunne en agent som arbeider i ett prosjekt,
/// endret et annet når kontakten bytter fane.
pub async fn passer(app: &App, okt: &Okt, aapent: &Aapent) -> Result<(), String> {
    // Utvidelsen melder samtalen flere ganger i sekundet. Uten en melding
    // vet vi ikke hvem som spør: det kan være et vindu som er avløst.
    let mut id = i_ruten(okt);
    for _ in 0..30 {
        if id.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        id = i_ruten(okt);
    }
    let Some(id) = id else {
        return Err("Samtalen er ikke lenger den som er åpen hos kunden. Ingenting er gjort.".into());
    };
    match db::samtale_prosjekt(&app.db, &id, okt.firma, &okt.kontakt, &okt.navn, aapent.id).await {
        Ok(p) if p == aapent.id => Ok(()),
        Ok(_) => Err("Samtalen gjelder et annet prosjekt enn det kunden har åpent nå. Ingenting er gjort. Be kunden åpne det riktige prosjektet, eller starte en ny samtale.".into()),
        Err(e) => {
            eprintln!("Samtaler: prosjektet til {id} kunne ikke leses: {e}");
            Err("Registeret over samtaler svarte ikke. Ingenting er gjort. Prøv igjen.".into())
        }
    }
}

async fn i_prosjektet(app: &App, p: &Person, prosjekt: Uuid) -> Result<i64, Feil> {
    let firma = crate::api::firma(p)?;
    match db::prosjekt(&app.db, firma, prosjekt).await? {
        Some(_) => Ok(firma),
        None => Err(Feil::ny(StatusCode::NOT_FOUND, "Prosjektet finnes ikke.")),
    }
}

/// `GET /api/prosjekter/{id}/samtaler`
pub async fn liste(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Sti(prosjekt): Sti<Uuid>) -> Svar {
    let firma = i_prosjektet(&app, &p, prosjekt).await?;
    let mut vises = None;
    if let Some(okt) = app.okter.til(&p) {
        if let Err(e) = registrer(&app, &okt).await {
            eprintln!("Samtaler: {e:#}");
        }
        vises = i_ruten(&okt);
    }
    let l: Vec<Value> = db::samtaler(&app.db, firma, prosjekt)
        .await?
        .into_iter()
        .map(|s| {
            let min = s.kontakt == p.id;
            let i_rute = min && vises.as_deref() == Some(s.id.as_str());
            let mut v = json!(s);
            v["min"] = json!(min);
            v["vises"] = json!(i_rute);
            v
        })
        .collect();
    Ok(Json(json!({ "samtaler": l })))
}

/// Ett innslag i samtalen, slik den vises for dem som bare leser.
fn innslag(m: &Value, forste: bool, agent: &str) -> Option<Value> {
    if m["partial"] == true {
        return None;
    }
    let tekst = m["text"].as_str().unwrap_or("").trim();
    let slag = m["say"].as_str().or_else(|| m["ask"].as_str())?;
    let ut = |hvem: &str, slag: &str, t: &str| Some(json!({ "ts": m["ts"], "hvem": hvem, "slag": slag, "agent": agent, "tekst": kutt(t, MAKS_TEKST) }));
    match (m["type"].as_str()?, slag) {
        _ if tekst.is_empty() => None,
        ("say", "text") if forste => ut("kunde", "tekst", tekst),
        ("say", "user_feedback") => ut("kunde", "tekst", tekst),
        ("say", "text" | "completion_result") => ut("agent", "tekst", tekst),
        ("ask", "followup") => {
            let v: Value = serde_json::from_str(tekst).unwrap_or(Value::Null);
            ut("agent", "tekst", v["question"].as_str().unwrap_or(tekst))
        }
        ("ask", "use_mcp_server") => {
            let v: Value = serde_json::from_str(tekst).ok()?;
            let a: Value = v["arguments"].as_str().and_then(|a| serde_json::from_str(a).ok()).unwrap_or(Value::Null);
            let navn = a["id"].as_str().or_else(|| a["command"].as_str()).or_else(|| a["name"].as_str());
            let verktoy = v["toolName"].as_str()?;
            ut("agent", "verktoy", &navn.map(|n| format!("{verktoy}: {n}")).unwrap_or_else(|| verktoy.to_string()))
        }
        _ => None,
    }
}

fn utskrift(l: &Lager, f: &Fasit, rot: &str, uid: u32) -> Vec<Value> {
    let mut ut = Vec::new();
    for d in l.tre(rot) {
        let agent = f.agenter.iter().find(|a| a.modus == d.modus).map(|a| a.navn.as_str()).unwrap_or(d.modus.as_str());
        let Ok(raa) = les_eid(&d.mappe.join("ui_messages.json"), uid, MAKS_MELDINGER) else { continue };
        let Ok(m) = serde_json::from_slice::<Vec<Value>>(&raa) else { continue };
        // Det første i en deloppgave er oppdraget fra Dirigent, ikke fra kunden.
        ut.extend(m.iter().enumerate().filter_map(|(i, m)| {
            let mut v = innslag(m, i == 0, agent)?;
            if i == 0 && d.id != rot {
                v["hvem"] = json!("oppdrag");
            }
            Some(v)
        }));
    }
    ut.sort_by_key(|v| v["ts"].as_i64().unwrap_or(0));
    ut
}

/// `GET /api/prosjekter/{id}/innsyn/{kontakt}/{sid}`: til lesing, for
/// alle i firmaet.
pub async fn en(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Sti((prosjekt, kontakt, sid)): Sti<(Uuid, String, String)>) -> Svar {
    let firma = i_prosjektet(&app, &p, prosjekt).await?;
    let finnes_ikke = || Feil::ny(StatusCode::NOT_FOUND, "Samtalen finnes ikke.");
    if !gyldig_id(&sid) || !forelder::gyldig_kontakt(&kontakt) {
        return Err(finnes_ikke());
    }
    // Registeret avgjør: firmaet, prosjektet og kontakten må stemme.
    let s = db::samtaler(&app.db, firma, prosjekt).await?.into_iter().find(|s| s.id == sid && s.kontakt == kontakt).ok_or_else(finnes_ikke)?;
    let uid = db::uid_til(&app.db, firma, &kontakt).await?.ok_or_else(finnes_ikke)?;
    let a = app.clone();
    let meldinger = tokio::task::spawn_blocking(move || {
        let l = Lager::les(&forelder::mapper(uid, firma, &kontakt).lager, uid);
        utskrift(&l, &a.fasit, &sid, uid)
    })
    .await
    .map_err(|e| Feil::ny(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({ "samtale": s, "meldinger": meldinger })))
}

async fn be_zoo(app: &App, p: &Person, k: Value) -> Result<(), Feil> {
    let okt = app.okter.til(p).ok_or_else(|| Feil::ny(StatusCode::CONFLICT, "Samtalen er ikke startet."))?;
    match okt.kommando(k, Duration::from_secs(10)).await {
        Some(v) if v["ok"] == true => Ok(()),
        Some(v) => Err(Feil::ny(StatusCode::BAD_GATEWAY, v["feil"].as_str().unwrap_or("Samtalen svarte med en feil.").to_string())),
        None => Err(Feil::ny(StatusCode::GATEWAY_TIMEOUT, "Samtalen svarte ikke. Den må være åpen i en fane.")),
    }
}

async fn egen(app: &App, p: &Person, prosjekt: Uuid, sid: &str) -> Result<i64, Feil> {
    let firma = i_prosjektet(app, p, prosjekt).await?;
    if gyldig_id(sid) && db::samtaler(&app.db, firma, prosjekt).await?.iter().any(|s| s.id == sid && s.kontakt == p.id) {
        return Ok(firma);
    }
    Err(Feil::ny(StatusCode::NOT_FOUND, "Samtalen finnes ikke blant dine."))
}

/// `POST /api/samtale/ny`: avbryter det som går, og viser en tom samtale.
pub async fn ny(State(app): State<Arc<App>>, Extension(p): Extension<Person>) -> Svar {
    be_zoo(&app, &p, json!({ "kommando": "ny" })).await?;
    Ok(Json(json!({ "ok": true })))
}

/// `POST /api/prosjekter/{id}/samtaler/{sid}/aapne`
pub async fn aapne(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Sti((prosjekt, sid)): Sti<(Uuid, String)>) -> Svar {
    egen(&app, &p, prosjekt, &sid).await?;
    be_zoo(&app, &p, json!({ "kommando": "aapne", "id": sid })).await?;
    Ok(Json(json!({ "ok": true })))
}

/// `DELETE /api/prosjekter/{id}/samtaler/{sid}`: kontakten sletter sin egen.
pub async fn slett(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Sti((prosjekt, sid)): Sti<(Uuid, String)>) -> Svar {
    let firma = egen(&app, &p, prosjekt, &sid).await?;
    be_zoo(&app, &p, json!({ "kommando": "slett_samtale", "id": sid })).await?;
    db::samtale_slettet(&app.db, &sid, firma, &p.id).await?;
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn deloppgavene_samles_under_roten_og_oppdraget_er_ikke_kundens() {
        let lager = std::env::temp_dir().join(format!("lager-{}", Uuid::new_v4()));
        let legg = |id: &str, hode: Value, m: Value| {
            let d = lager.join("tasks").join(id);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("history_item.json"), hode.to_string()).unwrap();
            std::fs::write(d.join("ui_messages.json"), m.to_string()).unwrap();
        };
        legg(
            "a",
            json!({ "id": "a", "ts": 5, "task": "Knekk platen", "mode": "dirigent" }),
            json!([{ "ts": 1, "type": "say", "say": "text", "text": "Knekk platen" }, { "ts": 5, "type": "say", "say": "completion_result", "text": "Ferdig" }]),
        );
        legg(
            "b",
            json!({ "id": "b", "ts": 4, "task": "x", "mode": "plate", "rootTaskId": "a" }),
            json!([{ "ts": 2, "type": "say", "say": "text", "text": "Lag flensen" }, { "ts": 3, "type": "ask", "ask": "followup", "text": "{\"question\":\"Hvilken kant?\"}" },
                { "ts": 4, "type": "ask", "ask": "use_mcp_server", "text": "{\"toolName\":\"call_command\",\"arguments\":\"{\\\"id\\\":\\\"sheet.flange\\\"}\"}" }]),
        );
        let uid = std::fs::metadata(&lager).unwrap().uid();
        let l = Lager::les(&lager, uid);
        assert_eq!(l.rot("b"), "a");
        assert_eq!(rot_i(&lager, "b".into(), uid), "a");
        assert_eq!(rot_i(&lager, "ukjent".into(), uid), "ukjent");
        let f = Fasit::les(Path::new("../hugr")).unwrap();
        let ut = utskrift(&l, &f, "a", uid);
        let kort: Vec<(&str, &str)> = ut.iter().map(|v| (v["hvem"].as_str().unwrap(), v["tekst"].as_str().unwrap())).collect();
        assert_eq!(kort, [("kunde", "Knekk platen"), ("oppdrag", "Lag flensen"), ("agent", "Hvilken kant?"), ("agent", "call_command: sheet.flange"), ("agent", "Ferdig")]);
        assert_eq!(ut[2]["agent"], "Plate");
        // Filer en annen bruker eier, leses ikke.
        assert!(Lager::les(&lager, uid + 1).0.is_empty());
        std::fs::remove_dir_all(&lager).unwrap();
    }

    #[test]
    fn id_en_kan_ikke_bli_en_sti() {
        assert!(gyldig_id("019b-aa"));
        assert!(!gyldig_id("../a") && !gyldig_id("") && !gyldig_id("a/b") && !gyldig_id("."));
    }
}
