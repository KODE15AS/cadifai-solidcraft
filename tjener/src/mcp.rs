//! MCP-tjeneren til drengen: de eneste verktøyene hugren har.
//!
//! Lista er fast. Hugren når aldri SolidCraft direkte, og heller ikke
//! filer, terminal, Git eller `docker.sock` (norm «hugr»). Hvert verktøy
//! utføres av tjeneren med `solidcraft-cli` i arbeidstreet til jobben, og
//! tjeneren committer resultatet på grenen til forslaget. Den kritiske
//! handlingen, å godta forslaget, finnes ikke her: den er knappen til
//! kunden i flaten.
//!
//! Protokollen er MCP over HTTP (JSON-RPC 2.0, `POST /mcp`). Tjeneren
//! lytter bare på kall fra maskinen selv, og kallet må ha nøkkelen til en
//! jobb som går nå. Nøkkelen lages når jobben starter og gjelder bare
//! arbeidstreet til den jobben.

use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, Arc, Mutex},
};

use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Map, Value};
use uuid::Uuid;

use crate::{api, cad, db, git, App};

/// Én jobb hos hugren.
pub struct Kjoring {
    pub forslag: Uuid,
    pub prosjekt: Uuid,
    pub prosjektnavn: String,
    pub firma: i64,
    pub person: String,
    pub person_navn: String,
    pub repo: PathBuf,
    pub tre: PathBuf,
    /// Commiten grenen til forslaget står på nå.
    pub hode: Mutex<String>,
    pub stopp: AtomicBool,
}

impl Kjoring {
    fn designfil(&self) -> PathBuf {
        self.tre.join(git::FIL)
    }
}

/// Svaret fra et verktøy.
pub struct Svar {
    pub innhold: Vec<Value>,
    pub feil: bool,
}

impl Svar {
    fn tekst(v: &Value) -> Svar {
        Svar { innhold: vec![json!({ "type": "text", "text": v.to_string() })], feil: false }
    }

    fn feil(tekst: impl Into<String>) -> Svar {
        Svar { innhold: vec![json!({ "type": "text", "text": tekst.into() })], feil: true }
    }
}

/// Den faste verktøylista.
pub fn verktoyliste() -> Value {
    json!([
        {
            "name": "les_design",
            "description": "Leser designet slik det er nå: parameterne (navn, uttrykk og verdi), stegene i tidslinjen og legemene med volum, areal og yttermål i mm. Kall dette først.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "endre_parameter",
            "description": "Endrer én parameter og regner designet på nytt. Navnet må finnes i les_design. Uttrykket er et tall med enhet («80 mm», «45 deg») eller et uttrykk med andre parametere («lengde / 2»). Endringen lagres som en commit på forslaget. Feiler et steg i tidslinjen etter endringen, blir ingenting endret.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "navn": { "type": "string", "description": "Navnet på parameteren, slik les_design viser det." },
                    "uttrykk": { "type": "string", "description": "Det nye uttrykket, for eksempel «80 mm»." }
                },
                "required": ["navn", "uttrykk"],
                "additionalProperties": false
            }
        },
        {
            "name": "lag_variant",
            "description": "Lager en variant av designet: flere parametere endres samlet, og resultatet lagres som én commit med navnet på varianten. Bruk dette når kunden ber om en variant, eller når flere mål må endres sammen.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "navn": { "type": "string", "description": "Kort navn på varianten, for eksempel «Lang utgave 120 mm»." },
                    "beskrivelse": { "type": "string", "description": "Én eller to setninger om hva som skiller varianten fra utgangspunktet." },
                    "parametre": { "type": "object", "description": "Parameterne som endres: navn → nytt uttrykk.", "additionalProperties": { "type": "string" } }
                },
                "required": ["navn", "parametre"],
                "additionalProperties": false
            }
        },
        {
            "name": "bilde",
            "description": "Tar et bilde av designet slik det er nå, så du kan se resultatet. Kunden ser de samme bildene i forslaget.",
            "inputSchema": {
                "type": "object",
                "properties": { "visning": { "type": "string", "enum": cad::VISNINGER, "description": "Hvor modellen ses fra. Standard er iso." } },
                "additionalProperties": false
            }
        },
        {
            "name": "eksporter_step",
            "description": "Eksporterer designet slik det er nå, som STEP (AP242), og kontrollerer fila med OpenCascade: gyldig form, lukkede legemer og volum mot det SolidCraft målte. Svaret sier om fila er produksjonsklar. Kunden laster den ned fra forslaget.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        }
    ])
}

fn kort(v: f64) -> Value {
    json!((v * 1000.0).round() / 1000.0)
}

/// Legemene i en måling, slik hugren og flaten ser dem.
pub fn legemer(maal: &Value) -> Value {
    let liste: Vec<Value> = maal["bodies"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|k| {
                    json!({
                        "navn": k["name"],
                        "volum_mm3": k["volume_mm3"].as_f64().map(kort),
                        "areal_mm2": k["area_mm2"].as_f64().map(kort),
                        "min": k["bbox"]["min"],
                        "maks": k["bbox"]["max"],
                        "flater": k["faces"],
                        "lukket": k["closed"],
                        "materiale": k["material"],
                        "masse_g": k["mass_g"].as_f64().map(kort),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Value::Array(liste)
}

fn stegfeil(maal: &Value) -> Vec<String> {
    maal["timeline"]
        .as_array()
        .map(|t| t.iter().filter(|s| !s["error"].is_null()).map(|s| format!("{}: {}", s["name"].as_str().unwrap_or("?"), s["error"].as_str().map(String::from).unwrap_or_else(|| s["error"].to_string()))).collect())
        .unwrap_or_default()
}

async fn les_design(app: &App, k: &Kjoring) -> anyhow::Result<Svar> {
    let design = tokio::fs::read(k.designfil()).await?;
    let (maal, parametre) = tokio::try_join!(app.cad.maal(&design), app.cad.parametre(&design))?;
    let parametre: Vec<Value> = parametre
        .iter()
        .map(|p| {
            let steg = p["source"] == "feature";
            let mut ut = json!({ "navn": p["name"], "uttrykk": p["expression"], "verdi": p["value"], "enhet": p["unit"], "kilde": if steg { "steg" } else { "bruker" } });
            if steg {
                ut["steg"] = p["feature"].clone();
                ut["inndata"] = p["input"].clone();
            }
            if !p["error"].is_null() {
                ut["feil"] = p["error"].clone();
            }
            if p["comment"].as_str().is_some_and(|c| !c.is_empty()) {
                ut["kommentar"] = p["comment"].clone();
            }
            ut
        })
        .collect();
    let tidslinje: Vec<Value> = maal["timeline"]
        .as_array()
        .map(|t| t.iter().map(|s| json!({ "id": s["id"], "navn": s["name"], "type": s["type"], "undertrykt": s["suppressed"], "feil": s["error"] })).collect())
        .unwrap_or_default();
    Ok(Svar::tekst(&json!({
        "prosjekt": k.prosjektnavn,
        "enheter": "mm",
        "parametre": parametre,
        "tidslinje": tidslinje,
        "legemer": legemer(&maal),
        "sum": { "volum_mm3": maal["total"]["volume_mm3"], "areal_mm2": maal["total"]["area_mm2"], "legemer": maal["body_count"] },
    })))
}

/// Endrer parametere i arbeidstreet og committer. Felles for
/// `endre_parameter` og `lag_variant`.
async fn endre(app: &App, k: &Kjoring, endringer: &Map<String, Value>, melding: impl FnOnce(&str) -> String) -> anyhow::Result<Result<Value, String>> {
    if endringer.is_empty() {
        return Ok(Err("Ingen parametere er oppgitt.".into()));
    }
    let design = tokio::fs::read(k.designfil()).await?;
    let kjente = app.cad.parametre(&design).await?;
    let mut fra_til = Vec::new();
    for (navn, uttrykk) in endringer {
        let Some(uttrykk) = uttrykk.as_str().map(str::trim).filter(|u| !u.is_empty() && u.len() <= 500) else {
            return Ok(Err(format!("Uttrykket for {navn} må være en tekst, for eksempel «80 mm».")));
        };
        // SolidCraft lager en ny parameter når navnet ikke finnes. Det
        // skal ikke en skrivefeil hos hugren gjøre.
        let Some(p) = kjente.iter().find(|p| p["name"].as_str() == Some(navn.as_str())) else {
            let navnene: Vec<&str> = kjente.iter().filter_map(|p| p["name"].as_str()).collect();
            return Ok(Err(format!("Designet har ingen parameter som heter «{navn}». Parameterne er: {}.", navnene.join(", "))));
        };
        fra_til.push((navn.clone(), p["expression"].as_str().unwrap_or("").to_string(), uttrykk.to_string()));
    }
    let (ny, svar) = match app.cad.endre(&design, endringer).await? {
        Ok(x) => x,
        Err(feil) => return Ok(Err(format!("SolidCraft godtok ikke endringen, og ingenting er endret: {feil}"))),
    };
    let (for_maal, etter) = tokio::try_join!(app.cad.maal(&design), app.cad.maal(&ny))?;
    let feil = stegfeil(&etter);
    if !feil.is_empty() {
        return Ok(Err(format!("Steg i tidslinjen feiler etter endringen, og ingenting er endret: {}", feil.join("; "))));
    }
    if for_maal["body_count"].as_i64().unwrap_or(0) > 0 && (etter["body_count"].as_i64().unwrap_or(0) == 0 || etter["total"]["volume_mm3"].as_f64().unwrap_or(0.0) <= 0.0) {
        return Ok(Err("Endringen gir et design uten legemer eller uten volum, og ingenting er endret. Sjekk fortegn og størrelser.".into()));
    }
    let liste = fra_til.iter().map(|(n, f, t)| format!("{n}: {f} → {t}")).collect::<Vec<_>>().join(", ");
    tokio::fs::write(k.designfil(), &ny).await?;
    let Some(commit) = git::arbeidstre_commit(&k.tre, &git::Forfatter::hugr(), &melding(&liste)).await? else {
        return Ok(Err("Verdiene er de samme som før. Ingenting er endret.".into()));
    };
    *k.hode.lock().unwrap() = commit.clone();
    db::forslag_hode(&app.db, k.forslag, &commit).await?;
    Ok(Ok(json!({
        "endret": fra_til.iter().map(|(n, f, t)| json!({ "navn": n, "fra": f, "til": t })).collect::<Vec<_>>(),
        "verdier": svar["changed"],
        "steg_regnet_paa_nytt": svar["recomputed"],
        "legemer": legemer(&etter),
        "volum_mm3": { "fra": for_maal["total"]["volume_mm3"], "til": etter["total"]["volume_mm3"] },
        "commit": commit,
    })))
}

async fn bilde(app: &App, k: &Kjoring, args: &Value) -> anyhow::Result<Svar> {
    let visning = args["visning"].as_str().filter(|v| cad::VISNINGER.contains(v)).unwrap_or("iso");
    let design = tokio::fs::read(k.designfil()).await?;
    let png = app.cad.bilde(&design, &cad::Kamera::Visning(visning.into()), 800, 600).await?;
    Ok(Svar {
        innhold: vec![
            json!({ "type": "text", "text": json!({ "visning": visning, "bredde": 800, "hoyde": 600 }).to_string() }),
            json!({ "type": "image", "data": STANDARD.encode(&png), "mimeType": "image/png" }),
        ],
        feil: false,
    })
}

async fn eksporter_step(app: &App, k: &Kjoring) -> anyhow::Result<Svar> {
    let design = tokio::fs::read(k.designfil()).await?;
    let hode = k.hode.lock().unwrap().clone();
    let e = api::lag_eksport(app, k.prosjekt, k.firma, &k.prosjektnavn, &hode, &design, "hugr", "Hugr").await?;
    Ok(Svar::tekst(&json!({
        "eksport": e.id,
        "produksjonsklar": e.produksjonsklar,
        "avvik": e.kontroll["avvik"],
        "bytes": e.bytes,
        "sha256": e.sha256,
        "occt": { "solider": e.kontroll["occt"]["solider"], "flater": e.kontroll["occt"]["flater"], "volum_mm3": e.kontroll["occt"]["volum_mm3"], "gyldig": e.kontroll["occt"]["gyldig"] },
        "volumavvik_prosent": e.kontroll["volumavvik_prosent"],
    })))
}

/// Utfører ett verktøy for jobben, og skriver steget i forslaget, så
/// kunden ser hva hugren gjorde.
pub async fn utfor(app: &App, k: &Kjoring, navn: &str, args: &Value) -> Svar {
    let tom = Map::new();
    let resultat: anyhow::Result<Svar> = match navn {
        "les_design" => les_design(app, k).await,
        "endre_parameter" => match (args["navn"].as_str(), args["uttrykk"].as_str()) {
            (Some(p), Some(u)) => {
                let mut m = Map::new();
                m.insert(p.to_string(), json!(u));
                endre(app, k, &m, |liste| format!("Parameter {liste}")).await.map(|r| match r {
                    Ok(v) => Svar::tekst(&v),
                    Err(f) => Svar::feil(f),
                })
            }
            _ => Ok(Svar::feil("endre_parameter trenger navn og uttrykk.")),
        },
        "lag_variant" => {
            let variant = args["navn"].as_str().map(str::trim).filter(|n| !n.is_empty()).unwrap_or("Variant").chars().take(120).collect::<String>();
            let beskrivelse = args["beskrivelse"].as_str().unwrap_or("").trim().chars().take(1000).collect::<String>();
            let r = endre(app, k, args["parametre"].as_object().unwrap_or(&tom), |liste| format!("Variant «{variant}»: {liste}\n\n{beskrivelse}").trim().to_string()).await;
            match r {
                Ok(Ok(mut v)) => {
                    v["variant"] = json!(variant);
                    let _ = db::forslag_tittel(&app.db, k.forslag, &variant).await;
                    Ok(Svar::tekst(&v))
                }
                Ok(Err(f)) => Ok(Svar::feil(f)),
                Err(e) => Err(e),
            }
        }
        "bilde" => bilde(app, k, args).await,
        "eksporter_step" => eksporter_step(app, k).await,
        annet => Ok(Svar::feil(format!("Verktøyet «{annet}» finnes ikke."))),
    };
    let svar = resultat.unwrap_or_else(|e| {
        eprintln!("MCP: {navn} feilet for forslag {}: {e:#}", k.forslag);
        Svar::feil(format!("Verktøyet feilet: {e}"))
    });
    // Steget kunden ser. Bildet selv ligger ikke i steget: flaten henter
    // det fra revisjonen.
    let tekst = svar.innhold.iter().find_map(|i| i["text"].as_str()).unwrap_or("");
    let lest: Value = serde_json::from_str(tekst).unwrap_or_else(|_| json!(tekst));
    let steg = json!({
        "tid": chrono::Utc::now(),
        "slag": "verktoy",
        "navn": navn,
        "argumenter": args,
        "ok": !svar.feil,
        "resultat": if navn == "les_design" && !svar.feil { json!({ "parametre": lest["parametre"].as_array().map(|a| a.len()), "legemer": lest["sum"]["legemer"], "volum_mm3": lest["sum"]["volum_mm3"] }) } else { lest },
        "revisjon": *k.hode.lock().unwrap(),
    });
    if let Err(e) = db::forslag_steg(&app.db, k.forslag, &steg).await {
        eprintln!("MCP: steget ble ikke skrevet: {e}");
    }
    svar
}

fn kjoring(app: &App, h: &HeaderMap) -> Option<Arc<Kjoring>> {
    let nokkel = h.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ")?;
    app.kjoringer.lock().unwrap().get(nokkel).cloned()
}

fn rpc_feil(id: &Value, kode: i64, melding: &str) -> Response {
    Json(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": kode, "message": melding } })).into_response()
}

/// `POST /mcp`
pub async fn kall(State(app): State<Arc<App>>, h: HeaderMap, Json(inn): Json<Value>) -> Response {
    let Some(k) = kjoring(&app, &h) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "jsonrpc": "2.0", "id": inn["id"], "error": { "code": -32001, "message": "Ingen jobb med denne nøkkelen går nå." } }))).into_response();
    };
    let id = inn["id"].clone();
    let metode = inn["method"].as_str().unwrap_or("");
    let resultat = match metode {
        "initialize" => json!({
            "protocolVersion": inn["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "cadifai-solidcraft", "version": env!("CARGO_PKG_VERSION") },
            "instructions": "Verktøyene til den assisterende hugren i Cadifai SolidCraft. De arbeider på ett design, i forslaget til én jobb.",
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": verktoyliste() }),
        "tools/call" => {
            let navn = inn["params"]["name"].as_str().unwrap_or("");
            let tomt = json!({});
            let args = if inn["params"]["arguments"].is_object() { &inn["params"]["arguments"] } else { &tomt };
            let svar = utfor(&app, &k, navn, args).await;
            json!({ "content": svar.innhold, "isError": svar.feil })
        }
        m if m.starts_with("notifications/") => return StatusCode::ACCEPTED.into_response(),
        _ => return rpc_feil(&id, -32601, "Metoden finnes ikke."),
    };
    Json(json!({ "jsonrpc": "2.0", "id": id, "result": resultat })).into_response()
}

pub async fn ikke_stotte() -> Response {
    (StatusCode::METHOD_NOT_ALLOWED, [(header::ALLOW, "POST")], "MCP-tjeneren tar bare POST.\n").into_response()
}
