//! Den assisterende hugren: en tynn løkke i tjeneren (norm «hugr»).
//!
//! Kunden skriver et oppdrag i flaten. Tjeneren lager et arbeidstre på en
//! ny gren og vekker hugren her. Hugren resonnerer gjennom Opper og
//! modellerer bare gjennom MCP-tjeneren til drengen (`mcp.rs`), som den
//! kaller over HTTP på maskinen selv, med nøkkelen til jobben. Den har
//! verken filer, terminal, Git eller SolidCraft direkte. Resultatet er en
//! gren kunden godtar eller forkaster med sin egen knapp.
//!
//! Valget av en tynn løkke framfor Zoo Code er gjort i første chat
//! (handover 28.12.2026): kunden trenger ikke et IDE, verktøylista er
//! fast, og løkka er lett å prøve og begrense. Rammene: tak på runder,
//! tid og tokens per jobb, og tak på tokens per firma per måned.
//!
//! Hvert kall til Opper merkes med firma og prosjekt (`X-Opper-Tags`) og
//! loggføres i `forbruk`.

use std::{
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};

use anyhow::{anyhow, bail};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::RngCore;
use serde_json::{json, Value};

use crate::{db, git, mcp::Kjoring, App};

const INSTRUKS: &str = include_str!("../../hugr/hugr.md");

enum Slutt {
    /// Hugren er ferdig og har svart kunden.
    Svar(String),
    Stoppet,
}

/// Starter jobben i bakgrunnen. Arbeidstreet og raden i `forslag` finnes.
pub fn start(app: Arc<App>, kjoring: Arc<Kjoring>, oppdrag: String, basis: String) {
    tokio::spawn(async move {
        let _plass = app.hugr_ko.acquire().await;
        let id = kjoring.forslag;
        let _ = db::forslag_status(&app.db, id, "arbeider").await;

        let mut b = [0u8; 32];
        rand::rng().fill_bytes(&mut b);
        let nokkel = URL_SAFE_NO_PAD.encode(b);
        app.kjoringer.lock().unwrap().insert(nokkel.clone(), kjoring.clone());

        let frist = Duration::from_secs(app.o.maks_sekunder);
        let resultat = tokio::time::timeout(frist, lokke(&app, &kjoring, &nokkel, &oppdrag)).await;

        app.kjoringer.lock().unwrap().remove(&nokkel);
        git::arbeidstre_fjern(&kjoring.repo, &kjoring.tre).await;

        let endret = *kjoring.hode.lock().unwrap() != basis;
        let (status, svar, feil) = match resultat {
            Ok(Ok(Slutt::Svar(svar))) => (if endret { "klart" } else { "uten_endring" }, svar, None),
            Ok(Ok(Slutt::Stoppet)) => ("stoppet", String::new(), Some("Jobben ble stoppet.".to_string())),
            Ok(Err(e)) => {
                eprintln!("Hugr: forslag {id} feilet: {e:#}");
                ("feilet", String::new(), Some(e.to_string()))
            }
            Err(_) => ("feilet", String::new(), Some(format!("Jobben tok mer enn {} minutter og ble stoppet.", frist.as_secs() / 60))),
        };
        if let Err(e) = db::forslag_ferdig(&app.db, id, status, &svar, feil.as_deref()).await {
            eprintln!("Hugr: slutten på forslag {id} ble ikke skrevet: {e}");
        }
        db::rort(&app.db, kjoring.prosjekt).await;
    });
}

async fn mcp(app: &App, nokkel: &str, id: u64, metode: &str, param: Value) -> anyhow::Result<Value> {
    let svar: Value = app
        .http
        .post(format!("http://127.0.0.1:{}/mcp", app.o.port))
        .bearer_auth(nokkel)
        .json(&json!({ "jsonrpc": "2.0", "id": id, "method": metode, "params": param }))
        .send()
        .await?
        .json()
        .await?;
    if !svar["error"].is_null() {
        bail!("MCP {metode}: {}", svar["error"]["message"].as_str().unwrap_or("ukjent feil"));
    }
    Ok(svar["result"].clone())
}

/// Kostnaden Opper oppgir for kallet, i USD.
fn kostnad(overskrift: Option<&str>, svar: &Value) -> Option<f64> {
    overskrift.and_then(|v| v.trim().parse::<f64>().ok()).or_else(|| svar["cost"].as_f64()).or_else(|| svar["cost"]["total"].as_f64()).or_else(|| svar["usage"]["cost"].as_f64())
}

/// Bytter bildene i samtalen med en tekst. Brukes hvis modellen ikke tar bilder.
fn uten_bilder(meldinger: &mut [Value]) -> bool {
    let mut fant = false;
    for m in meldinger.iter_mut() {
        if m["content"].as_array().is_some_and(|deler| deler.iter().any(|d| d["type"] == "image_url")) {
            m["content"] = json!("(Bildet er tatt og vises for kunden, men kan ikke vises her.)");
            fant = true;
        }
    }
    fant
}

async fn lokke(app: &App, k: &Kjoring, nokkel: &str, oppdrag: &str) -> anyhow::Result<Slutt> {
    let Some(opper) = app.o.opper_nokkel.as_deref() else {
        bail!("Nøkkelen til Opper er ikke levert.");
    };
    mcp(app, nokkel, 1, "initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "cadifai-solidcraft-hugr", "version": env!("CARGO_PKG_VERSION") } })).await?;
    let liste = mcp(app, nokkel, 2, "tools/list", json!({})).await?;
    let verktoy: Vec<Value> = liste["tools"]
        .as_array()
        .ok_or_else(|| anyhow!("MCP-tjeneren ga ingen verktøy"))?
        .iter()
        .map(|v| json!({ "type": "function", "function": { "name": v["name"], "description": v["description"], "parameters": v["inputSchema"] } }))
        .collect();

    let mut meldinger = vec![
        json!({ "role": "system", "content": INSTRUKS }),
        json!({ "role": "user", "content": format!("Prosjekt: {}\nOppdrag fra {}:\n\n{}", k.prosjektnavn, k.person_navn, oppdrag) }),
    ];
    let merker = format!("tjeneste:cadifai-solidcraft, firma:{}, prosjekt:{}", k.firma, k.prosjekt);
    let mut brukt: i64 = 0;
    let mut kall_id = 10u64;

    for _runde in 0..app.o.maks_runder {
        if k.stopp.load(Ordering::Relaxed) {
            return Ok(Slutt::Stoppet);
        }
        if brukt > app.o.maks_tokens_jobb {
            bail!("Jobben brukte mer enn taket på {} tokens og ble stoppet.", app.o.maks_tokens_jobb);
        }
        let mut forsok = 0;
        let (svar, overskrift, ms) = loop {
            forsok += 1;
            let start = Instant::now();
            let r = app
                .http
                .post(format!("{}/chat/completions", app.o.opper_base))
                .bearer_auth(opper)
                .header("X-Opper-Tags", &merker)
                .json(&json!({ "model": app.o.modell, "messages": meldinger, "tools": verktoy, "tool_choice": "auto", "max_tokens": 4096 }))
                .send()
                .await
                .map_err(|e| anyhow!("Opper svarte ikke: {}", e.without_url()))?;
            let status = r.status();
            let overskrift = r.headers().get("x-opper-cost").and_then(|v| v.to_str().ok()).map(String::from);
            let tekst = r.text().await.unwrap_or_default();
            if status.is_success() {
                let svar: Value = serde_json::from_str(&tekst).map_err(|_| anyhow!("Opper ga et svar som ikke kan leses."))?;
                break (svar, overskrift, start.elapsed().as_millis() as i64);
            }
            // En modell som ikke tar bilder: prøv én gang til uten dem.
            if status.as_u16() == 400 && forsok == 1 && uten_bilder(&mut meldinger) {
                continue;
            }
            if (status.as_u16() == 429 || status.is_server_error()) && forsok < 3 {
                tokio::time::sleep(Duration::from_secs(2 * forsok)).await;
                continue;
            }
            let kort: String = serde_json::from_str::<Value>(&tekst).ok().and_then(|v| v["error"]["message"].as_str().or(v["error"].as_str()).or(v["detail"].as_str()).map(String::from)).unwrap_or_default().chars().take(300).collect();
            bail!("Opper svarte {}{}", status.as_u16(), if kort.is_empty() { String::new() } else { format!(": {kort}") });
        };

        let (inn, ut) = (svar["usage"]["prompt_tokens"].as_i64().unwrap_or(0), svar["usage"]["completion_tokens"].as_i64().unwrap_or(0));
        brukt += inn + ut;
        let modell = svar["model"].as_str().unwrap_or(&app.o.modell);
        db::logg_forbruk(&app.db, k.firma, Some(k.prosjekt), Some(k.forslag), None, &k.person, &k.person_navn, modell, inn, ut, kostnad(overskrift.as_deref(), &svar), ms).await;

        let melding = &svar["choices"][0]["message"];
        if melding.is_null() {
            bail!("Opper ga et svar uten melding.");
        }
        let tekst = melding["content"].as_str().unwrap_or("").trim().to_string();
        let kall: Vec<Value> = melding["tool_calls"].as_array().cloned().unwrap_or_default();
        if kall.is_empty() {
            return Ok(Slutt::Svar(tekst));
        }
        if !tekst.is_empty() {
            let _ = db::forslag_steg(&app.db, k.forslag, &json!({ "tid": chrono::Utc::now(), "slag": "tekst", "tekst": tekst })).await;
        }
        meldinger.push(json!({ "role": "assistant", "content": melding["content"], "tool_calls": kall }));

        let mut bilder = Vec::new();
        for c in &kall {
            if k.stopp.load(Ordering::Relaxed) {
                return Ok(Slutt::Stoppet);
            }
            let navn = c["function"]["name"].as_str().unwrap_or("");
            let args: Value = match &c["function"]["arguments"] {
                Value::String(s) if s.trim().is_empty() => json!({}),
                Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!({ "_ugyldig": s })),
                Value::Object(o) => Value::Object(o.clone()),
                _ => json!({}),
            };
            kall_id += 1;
            let resultat = mcp(app, nokkel, kall_id, "tools/call", json!({ "name": navn, "arguments": args })).await?;
            let mut tekster = Vec::new();
            for del in resultat["content"].as_array().into_iter().flatten() {
                match del["type"].as_str() {
                    Some("text") => tekster.push(del["text"].as_str().unwrap_or("").to_string()),
                    Some("image") => bilder.push(format!("data:{};base64,{}", del["mimeType"].as_str().unwrap_or("image/png"), del["data"].as_str().unwrap_or(""))),
                    _ => {}
                }
            }
            let mut innhold = tekster.join("\n");
            if resultat["isError"].as_bool().unwrap_or(false) {
                innhold = format!("FEIL: {innhold}");
            }
            meldinger.push(json!({ "role": "tool", "tool_call_id": c["id"], "content": innhold }));
        }
        if !bilder.is_empty() {
            let mut deler = vec![json!({ "type": "text", "text": "Bildet fra verktøyet bilde:" })];
            deler.extend(bilder.into_iter().map(|url| json!({ "type": "image_url", "image_url": { "url": url } })));
            meldinger.push(json!({ "role": "user", "content": deler }));
        }
    }
    bail!("Hugren ble ikke ferdig på {} runder og ble stoppet.", app.o.maks_runder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kostnaden_leses_fra_overskrift_eller_svar() {
        assert_eq!(kostnad(Some("0.0123"), &json!({})), Some(0.0123));
        assert_eq!(kostnad(None, &json!({ "cost": 0.5 })), Some(0.5));
        assert_eq!(kostnad(None, &json!({ "cost": { "total": 0.25 } })), Some(0.25));
        assert_eq!(kostnad(Some("tull"), &json!({})), None);
    }

    #[test]
    fn bilder_kan_tas_ut_av_samtalen() {
        let mut m = vec![json!({ "role": "user", "content": "hei" }), json!({ "role": "user", "content": [ { "type": "text", "text": "Bildet" }, { "type": "image_url", "image_url": { "url": "data:x" } } ] })];
        assert!(uten_bilder(&mut m));
        assert!(m[1]["content"].is_string());
        assert!(!uten_bilder(&mut m));
    }

    #[test]
    fn instruksen_er_med() {
        assert!(INSTRUKS.contains("les_design") && INSTRUKS.contains("lag_variant") && INSTRUKS.contains("eksporter_step"));
    }
}
