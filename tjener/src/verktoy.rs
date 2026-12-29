//! MCP-tjenerne til agentene i samtalen: verktøyene, og hva de slipper til.
//!
//! Navnene og argumentene er de samme som i SolidCrafts egen MCP-tjener,
//! fordi veiledningene agentene får, bruker dem. Selve arbeidet gjøres i
//! den åpne fanen (`bro.rs`).
//!
//! Tre tjenere, og fasiten (`hugr/agenter.json`) sier hvem som får hvilken:
//! - `cadifai`: leser og endrer.
//! - `cadifai-les`: leser.
//! - `cadifai-eksport`: leser, og lager STEP.
//!
//! Hva en kommando får gjøre, avgjøres her og ikke i reglene. Lista er en
//! tillatt-liste: en ny kommando i en ny utgave av SolidCraft er stengt
//! til den er vurdert. Ingen verktøy lagrer. «Lagre» er kundens knapp.

use std::{collections::BTreeMap, path::Path, sync::Arc};

use anyhow::Context;
use axum::{
    extract::{Path as Sti, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Map, Value};

use crate::{api, cad, git, okt::{Aapent, Okt}, samtaler, App};

pub const TJENERE: [&str; 3] = ["cadifai", "cadifai-les", "cadifai-eksport"];

/// Lengste svar til agenten, i tegn. Alt den får, betales på nytt i hvert kall.
const MAKS_SVAR: usize = 60_000;
const MAKS_STEG: usize = 200;

/// Familiene der alle kommandoer er sluppet til, utenom `STENGT`.
const FAMILIER: [&str; 22] = [
    "sketch", "solid", "surface", "sheet", "construct", "parameters", "timeline", "inspect", "component", "occurrence", "joint", "body", "model", "face", "selection", "select", "expr", "appearance",
    "material", "contact", "motion", "named_selection",
];

/// Enkeltkommandoer fra familier som ellers er stengt.
const ENKELTE: [&str; 17] = [
    "edit.undo", "edit.redo", "view.apply", "view.fit", "view.home", "view.front", "view.back", "view.left", "view.right", "view.top", "view.bottom", "view.isometric", "view.list", "assembly.bom",
    "assembly.mass_properties", "assembly.stability", "assembly.constraint.create",
];

/// Leser eller skriver filer, går til et annet design, eller endrer noe
/// utenfor designet.
const STENGT: [&str; 36] = [
    "sketch.insert_dxf", "sketch.insert_svg", "sketch.drawing_bounds", "sketch.export_dxf", "sketch.export_svg", "sketch.update_references", "sketch.replace", "sheet.export_dxf", "sheet.export_bend_table",
    "sheet.rule_library", "parameters.export", "parameters.import", "timeline.export_script", "timeline.add", "inspect.where_used", "inspect.compare_picture", "component.edit_in_place", "component.finish_edit",
    "component.paste_from_design", "component.insert_design", "component.update_links", "component.relink", "component.set_link_parameters", "component.link_mode", "component.replace_with_link",
    "component.links", "component.save_part", "component.split_all", "component.metadata.set", "motion.export", "motion.export_animation", "appearance.library", "appearance.favorite", "parameters.favorite",
    "sketch.options", "body.print_face",
];

/// Kommandoene som bare leser. Tjenerne uten skriving har bare disse.
const LESER: [&str; 45] = [
    "parameters.list", "parameters.users", "timeline.inspect", "timeline.dependents", "inspect.minimum_radius", "inspect.center_of_mass", "inspect.overhang.report", "inspect.thickness", "inspect.continuity",
    "inspect.control_net", "inspect.interference", "inspect.check_body", "inspect.clearance", "inspect.free_occurrences", "inspect.hole_stacks", "inspect.holes", "inspect.machinability",
    "inspect.classify_points", "inspect.distance_to_body", "inspect.face_kernel_info", "inspect.surface_types", "inspect.measure", "inspect.silhouette", "inspect.section.list", "component.list", "joint.list",
    "joint.inspect", "joint.find_limits", "body.mass", "body.edge_lines", "model.control_net", "model.edges", "model.faces", "model.threads", "model.body_features", "selection.get", "expr.evaluate",
    "material.list", "material.inspect", "contact.list", "contact.check", "named_selection.list", "sheet.measure_body", "assembly.bom", "assembly.mass_properties",
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Adgang {
    Endre,
    Les,
}

pub fn tillatt(id: &str, adgang: Adgang) -> bool {
    match adgang {
        Adgang::Les => LESER.contains(&id),
        Adgang::Endre => ENKELTE.contains(&id) || (id.split_once('.').is_some_and(|(f, _)| FAMILIER.contains(&f)) && !STENGT.contains(&id)),
    }
}

/// Sant når argumentene peker på en fil eller en adresse. Kommandoene som
/// er sluppet til, trenger det ikke, og noen av dem tar likevel imot det.
fn peker_ut(v: &Value) -> bool {
    match v {
        Value::String(s) => s.starts_with('/') || s.contains("://") || s.contains("..\\") || s.contains("../"),
        Value::Array(a) => a.iter().any(peker_ut),
        Value::Object(o) => o.iter().any(|(k, v)| matches!(k.as_str(), "file" | "files" | "folder" | "output_path") && !v.is_boolean() && !v.is_null() || peker_ut(v)),
        _ => false,
    }
}

fn kontroller(id: &str, param: &Value, adgang: Adgang) -> Result<(), String> {
    if !tillatt(id, adgang) {
        return Err(match adgang {
            Adgang::Les if tillatt(id, Adgang::Endre) => format!("{id} er ikke blant kommandoene du kan bruke. Du har bare lesing."),
            _ => format!("{id} er ikke tilgjengelig i Cadifai 3D-CAD. Bruk find_commands for å finne en som er det."),
        });
    }
    if !(param.is_object() || param.is_null()) {
        return Err(format!("{id}: params må være et objekt."));
    }
    if peker_ut(param) {
        return Err(format!("{id}: filer og adresser kan ikke brukes her."));
    }
    Ok(())
}

pub struct Kommando {
    navn: String,
    doc: String,
    skjema: Value,
}

/// Kommandoene i den pinnede utgaven, bare dem som er sluppet til.
pub struct Katalog(BTreeMap<String, Kommando>);

impl Katalog {
    pub fn les(fil: &Path) -> anyhow::Result<Katalog> {
        let alle: Vec<Value> = serde_json::from_slice(&std::fs::read(fil).with_context(|| fil.display().to_string())?)?;
        let k = Self::fra(alle);
        // Et navn i listene som ikke finnes, betyr at SolidCraft er byttet
        // uten at listene er gått gjennom.
        let borte: Vec<&str> = ENKELTE.iter().chain(LESER.iter()).copied().filter(|id| !k.0.contains_key(*id)).collect();
        anyhow::ensure!(borte.is_empty(), "kommandoer i tillatt-lista finnes ikke i SolidCraft: {}", borte.join(", "));
        Ok(k)
    }

    fn fra(alle: Vec<Value>) -> Katalog {
        Katalog(
            alle.into_iter()
                .filter(|k| k["planned"] != true)
                .filter_map(|mut k| {
                    let id = k["id"].as_str()?.to_string();
                    tillatt(&id, Adgang::Endre).then(|| {
                        let t = |f: &str| k[f].as_str().unwrap_or("").to_string();
                        let (navn, doc) = (t("label"), t("params"));
                        (id, Kommando { navn, doc, skjema: k["input"].take() })
                    })
                })
                .collect(),
        )
    }

    fn finn(&self, sporring: &str, maks: usize, adgang: Adgang) -> Vec<Value> {
        let ord: Vec<String> = sporring.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|o| o.len() > 1).map(String::from).collect();
        let mut treff: Vec<(usize, &String, &Kommando)> = self
            .0
            .iter()
            .filter(|(id, _)| tillatt(id, adgang))
            .filter_map(|(id, k)| {
                let (i, n, d) = (id.to_lowercase(), k.navn.to_lowercase(), k.doc.to_lowercase());
                let p: usize = ord.iter().map(|o| if i.contains(o.as_str()) { 6 } else { 0 } + if n.contains(o.as_str()) { 4 } else { 0 } + usize::from(d.contains(o.as_str()))).sum();
                (p > 0).then_some((p, id, k))
            })
            .collect();
        treff.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.len().cmp(&b.1.len())));
        treff.into_iter().take(maks).map(|(_, id, k)| json!({ "id": id, "label": k.navn, "params": kutt(&k.doc, 1500) })).collect()
    }
}

fn kutt(t: &str, maks: usize) -> String {
    if t.chars().count() <= maks {
        t.to_string()
    } else {
        format!("{} … (kuttet)", t.chars().take(maks).collect::<String>())
    }
}

fn adgang(tjener: &str) -> Adgang {
    if tjener == "cadifai" {
        Adgang::Endre
    } else {
        Adgang::Les
    }
}

fn verktoyliste(tjener: &str) -> Vec<Value> {
    let v = |navn: &str, om: &str, felt: Value, krever: &[&str]| json!({ "name": navn, "description": om, "inputSchema": { "type": "object", "properties": felt, "required": krever } });
    let mut ut = vec![
        v("find_commands", "Find the commands that best match the words, each with its parameters. Search in English.", json!({ "query": { "type": "string" }, "limit": { "type": "integer", "minimum": 1, "maximum": 25 } }), &["query"]),
        v("list_commands", "List command ids and labels. Give a prefix such as \"sheet.\" to keep it short.", json!({ "prefix": { "type": "string" }, "filter": { "type": "string" } }), &[]),
        v("describe_command", "One command's parameter documentation. With schemas: true also the JSON Schema of its input.", json!({ "id": { "type": "string" }, "schemas": { "type": "boolean" } }), &["id"]),
        v(
            "inspect_design",
            "Read the open design: parameters, timeline (with errors), bodies with measurements, sketches and the customer's selection. Call this first.",
            json!({ "measure": { "type": "boolean" }, "timeline": { "enum": [true, false, "summary"] }, "bodies": { "enum": [true, false, "names"] } }),
            &[],
        ),
        v("measure", "Measure bodies, or one or two picked faces, edges or vertices (items).", json!({ "body": { "type": "string" }, "items": { "type": "array", "items": { "type": "object" } }, "summary": { "type": "boolean" } }), &[]),
        v("body_topology", "The faces and edges of a body, with index, name and a point that picks each.", json!({ "body": { "type": "string" } }), &["body"]),
        v("screenshot", "A picture of the design as it is now.", json!({ "view": { "type": "string", "enum": cad::VISNINGER } }), &[]),
        v("call_command", "Run one command by id with its params. Failures leave the design unchanged.", json!({ "id": { "type": "string" }, "params": { "type": "object" } }), &["id"]),
        v("execute", "Same as call_command.", json!({ "command": { "type": "string" }, "params": { "type": "object" } }), &["command"]),
    ];
    if tjener == "cadifai" {
        ut.push(v(
            "batch",
            "Run several commands in order. The first failure stops it and undoes the steps before it.",
            json!({ "commands": { "type": "array", "maxItems": MAKS_STEG, "items": { "type": "object", "properties": { "command": { "type": "string" }, "params": { "type": "object" } }, "required": ["command"] } } }),
            &["commands"],
        ));
        ut.push(v("set_parameter", "Create or change a user parameter and recompute.", json!({ "name": { "type": "string" }, "expression": { "type": ["string", "number"] }, "value": { "type": ["string", "number"] }, "unit": { "type": "string" }, "comment": { "type": "string" } }), &["name"]));
        ut.push(v("undo", "Undo the latest change.", json!({}), &[]));
        ut.push(v("redo", "Redo the latest undone change.", json!({}), &[]));
    }
    if tjener == "cadifai-eksport" {
        ut.push(v("eksporter_step", "Lager en STEP-fil (AP242) av designet slik det er nå, og kontrollerer den med OpenCascade. Svaret sier om fila er produksjonsklar. Kunden laster den ned under Eksport.", json!({}), &[]));
    }
    ut
}

/// Navnene på verktøyene, til lista over det Zoo Code godkjenner selv.
pub fn navn(tjener: &str) -> Vec<String> {
    verktoyliste(tjener).iter().filter_map(|v| v["name"].as_str().map(String::from)).collect()
}

type Ut = Result<Vec<Value>, String>;

fn tekst(v: &Value) -> Vec<Value> {
    vec![json!({ "type": "text", "text": kutt(&v.to_string(), MAKS_SVAR) })]
}

struct Kall<'a> {
    app: &'a App,
    okt: &'a Okt,
    prosjekt: Aapent,
    adgang: Adgang,
}

impl Kall<'_> {
    async fn fane(&self, metode: &str, param: Value) -> Result<Value, String> {
        self.okt.bro.spor(self.prosjekt.id, json!({ "metode": metode, "param": param })).await
    }

    async fn kommando(&self, id: &str, param: &Value) -> Result<Value, String> {
        kontroller(id, param, self.adgang)?;
        let param = if param.is_null() { json!({}) } else { param.clone() };
        self.fane("engine.execute", json!({ "command": id, "params": param })).await
    }

    async fn design(&self) -> Result<Vec<u8>, String> {
        let v = self.fane("document.export", json!({})).await?;
        let t = v["text"].as_str().ok_or("Editoren ga ikke fra seg designet.")?;
        if t.len() > api::MAKS_DESIGN {
            return Err("Designet er større enn 16 MiB.".into());
        }
        Ok(t.as_bytes().to_vec())
    }

    async fn sett_parameter(&self, a: &Value) -> Result<Value, String> {
        let navn = a["name"].as_str().filter(|n| !n.is_empty()).ok_or("set_parameter trenger name.")?;
        let uttrykk = [&a["expression"], &a["value"]].into_iter().find(|v| !v.is_null()).ok_or("set_parameter trenger expression.")?;
        let uttrykk = uttrykk.as_str().map(String::from).unwrap_or_else(|| uttrykk.to_string());
        let naa = self.fane("document.inspect", json!({ "timeline": false, "bodies": false })).await?;
        let finnes = naa["params"].as_array().is_some_and(|p| p.iter().any(|p| p["name"] == navn));
        let mut param = Map::from_iter([("name".to_string(), json!(navn)), ("expression".to_string(), json!(uttrykk))]);
        if !finnes {
            for felt in ["unit", "comment"] {
                if a[felt].is_string() {
                    param.insert(felt.into(), a[felt].clone());
                }
            }
        }
        self.kommando(if finnes { "parameters.change" } else { "parameters.add" }, &Value::Object(param)).await
    }

    async fn eksporter(&self) -> Result<Value, String> {
        let design = self.design().await?;
        let repo = git::repo(self.app, self.okt.firma, self.prosjekt.id);
        // Eksporten hører til en revisjon bare når designet er lagret slik.
        let hode = git::hode(&repo, "main").await.ok().flatten();
        let lagret = match &hode {
            Some(h) => git::les(&repo, h).await.is_ok_and(|t| t == design),
            None => false,
        };
        let rev = if lagret { hode.unwrap_or_default() } else { "ulagret".to_string() };
        let e = api::lag_eksport(self.app, self.prosjekt.id, self.okt.firma, &self.prosjekt.navn, &rev, &design, &self.okt.kontakt, &self.okt.navn).await.map_err(|e| format!("Eksporten feilet: {e}"))?;
        Ok(json!({ "eksport": e.id, "produksjonsklar": e.produksjonsklar, "lagret_revisjon": lagret, "bytes": e.bytes, "kontroll": e.kontroll }))
    }

    async fn utfor(&self, navn: &str, a: &Value) -> Ut {
        let katalog = &self.app.katalog;
        Ok(match navn {
            "find_commands" => tekst(&json!(katalog.finn(a["query"].as_str().unwrap_or(""), a["limit"].as_u64().unwrap_or(5).clamp(1, 25) as usize, self.adgang))),
            "list_commands" => {
                let (prefiks, filter) = (a["prefix"].as_str().unwrap_or("").to_lowercase(), a["filter"].as_str().unwrap_or("").to_lowercase());
                let l: Vec<Value> = katalog
                    .0
                    .iter()
                    .filter(|(id, k)| tillatt(id, self.adgang) && id.starts_with(&prefiks) && (id.contains(&filter) || k.navn.to_lowercase().contains(&filter)))
                    .map(|(id, k)| json!({ "id": id, "label": k.navn }))
                    .collect();
                tekst(&json!(l))
            }
            "describe_command" => {
                let id = a["id"].as_str().unwrap_or("");
                let k = katalog.0.get(id).filter(|_| tillatt(id, self.adgang)).ok_or_else(|| format!("{id} er ikke tilgjengelig. Bruk find_commands."))?;
                let mut v = json!({ "id": id, "label": k.navn, "params": k.doc });
                if a["schemas"] == true {
                    v["input"] = k.skjema.clone();
                }
                tekst(&v)
            }
            "inspect_design" => {
                let mut p = json!({ "measure": a["measure"].as_bool().unwrap_or(true) });
                for felt in ["timeline", "bodies"] {
                    if !a[felt].is_null() {
                        p[felt] = a[felt].clone();
                    }
                }
                let mut v = self.fane("document.inspect", p).await?;
                v["name"] = json!(self.prosjekt.navn);
                tekst(&v)
            }
            "measure" => tekst(&self.kommando("inspect.measure", a).await?),
            "body_topology" => {
                let p = json!({ "body": a["body"] });
                tekst(&json!({ "faces": self.kommando("model.faces", &p).await?, "edges": self.kommando("model.edges", &p).await? }))
            }
            "screenshot" => {
                let visning = a["view"].as_str().filter(|v| cad::VISNINGER.contains(v)).unwrap_or("iso");
                let design = self.design().await?;
                let png = self.app.cad.bilde(&design, &cad::Kamera::Visning(visning.into()), 800, 600).await.map_err(|e| format!("Bildet ble ikke tegnet: {e}"))?;
                vec![json!({ "type": "text", "text": format!("view: {visning}, 800 x 600") }), json!({ "type": "image", "data": STANDARD.encode(png), "mimeType": "image/png" })]
            }
            "call_command" => tekst(&self.kommando(a["id"].as_str().unwrap_or(""), &a["params"]).await?),
            "execute" => tekst(&self.kommando(a["command"].as_str().unwrap_or(""), &a["params"]).await?),
            "batch" => {
                let steg = a["commands"].as_array().filter(|s| !s.is_empty()).ok_or("batch trenger commands.")?;
                if steg.len() > MAKS_STEG {
                    return Err(format!("Høyst {MAKS_STEG} steg i én batch."));
                }
                let mut rene = Vec::new();
                for (i, s) in steg.iter().enumerate() {
                    let id = s["command"].as_str().unwrap_or("");
                    kontroller(id, &s["params"], self.adgang).map_err(|f| format!("Steg {i}: {f} Ingenting er kjørt."))?;
                    rene.push(json!({ "command": id, "params": if s["params"].is_null() { json!({}) } else { s["params"].clone() } }));
                }
                let v = self.fane("engine.batch", json!({ "commands": rene, "rollback": true })).await?;
                if !v["failed"].is_null() {
                    return Err(kutt(&v.to_string(), MAKS_SVAR));
                }
                tekst(&v)
            }
            "set_parameter" => tekst(&self.sett_parameter(a).await?),
            "undo" => tekst(&self.fane("cadifai.undo", json!({})).await?),
            "redo" => tekst(&self.kommando("edit.redo", &Value::Null).await?),
            "eksporter_step" => tekst(&self.eksporter().await?),
            annet => return Err(format!("Verktøyet {annet} finnes ikke.")),
        })
    }
}

async fn verktoykall(app: &App, okt: &Okt, tjener: &str, navn_: &str, a: &Value) -> Ut {
    if !navn(tjener).iter().any(|n| n == navn_) {
        return Err(format!("Verktøyet {navn_} finnes ikke her."));
    }
    let Some(prosjekt) = okt.bro.aapent() else {
        return Err("Editoren er ikke åpen i noen fane, så designet kan ikke leses eller endres nå. Be kunden åpne prosjektet.".into());
    };
    samtaler::passer(app, okt, &prosjekt).await?;
    Kall { app, okt, prosjekt, adgang: adgang(tjener) }.utfor(navn_, a).await
}

/// `POST /mcp/<merke>/<tjener>`
pub async fn mcp(State(app): State<Arc<App>>, Sti((merke, tjener)): Sti<(String, String)>, Json(inn): Json<Value>) -> Response {
    let id = inn["id"].clone();
    let (Some(okt), true) = (app.okter.med_merke(&merke), TJENERE.contains(&tjener.as_str())) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32001, "message": "Samtalen er avsluttet." } }))).into_response();
    };
    let resultat = match inn["method"].as_str().unwrap_or("") {
        "initialize" => json!({
            "protocolVersion": inn["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": tjener, "version": env!("CARGO_PKG_VERSION") },
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": verktoyliste(&tjener) }),
        "tools/call" => {
            let tomt = json!({});
            let a = Some(&inn["params"]["arguments"]).filter(|a| a.is_object()).unwrap_or(&tomt);
            match verktoykall(&app, &okt, &tjener, inn["params"]["name"].as_str().unwrap_or(""), a).await {
                Ok(innhold) => json!({ "content": innhold, "isError": false }),
                Err(f) => json!({ "content": [{ "type": "text", "text": f }], "isError": true }),
            }
        }
        m if m.starts_with("notifications/") => return StatusCode::ACCEPTED.into_response(),
        _ => return Json(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "Metoden finnes ikke." } })).into_response(),
    };
    Json(json!({ "jsonrpc": "2.0", "id": id, "result": resultat })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stengte_familier_slipper_ikke_gjennom() {
        for id in [
            "file.save", "file.open", "document.import", "doc.open", "plugin.install", "library.add", "settings.set", "config.set", "tab.close", "panel.show", "browser.visibility", "assistant.ask", "ui.click", "engine.script",
            "edit.checkpoint", "view.layout", "sketch.export_dxf", "component.save_part", "assembly.propagate", "", "solid", "solidx.box",
        ] {
            assert!(!tillatt(id, Adgang::Endre), "{id}");
            assert!(!tillatt(id, Adgang::Les), "{id}");
        }
        for id in ["solid.box", "sheet.flange", "parameters.add", "edit.undo", "sketch.create"] {
            assert!(tillatt(id, Adgang::Endre), "{id}");
            assert!(!tillatt(id, Adgang::Les), "{id}");
        }
    }

    #[test]
    fn det_som_leses_er_ogsaa_aapent_for_den_som_endrer() {
        assert!(LESER.iter().all(|id| tillatt(id, Adgang::Endre)));
    }

    #[test]
    fn filer_og_adresser_stoppes() {
        for p in [json!({ "path": "/upload/x.step" }), json!({ "a": [{ "b": "https://x" }] }), json!({ "file": "x.sc" }), json!({ "p": "../x" })] {
            assert!(kontroller("solid.box", &p, Adgang::Endre).is_err(), "{p}");
        }
        // `path` er også en kurve i en skisse.
        assert!(kontroller("solid.sweep", &json!({ "path": "Sketch2", "h": "lengde / 2" }), Adgang::Endre).is_ok());
    }

    #[test]
    fn bare_tjeneren_som_endrer_har_verktoy_som_endrer() {
        for t in ["cadifai-les", "cadifai-eksport"] {
            for v in ["batch", "set_parameter", "undo", "redo"] {
                assert!(!navn(t).contains(&v.to_string()));
            }
        }
        assert!(navn("cadifai-eksport").contains(&"eksporter_step".to_string()));
        assert!(!navn("cadifai").iter().any(|n| n.contains("save") || n.contains("lagre")));
    }

    #[test]
    fn katalogen_viser_bare_det_som_er_sluppet_til() {
        let k = Katalog::fra(vec![json!({ "id": "sheet.flange", "label": "Flange", "params": "edge, height", "input": {} }), json!({ "id": "file.save", "label": "Save flange", "params": "", "input": {} })]);
        let t = k.finn("flange", 5, Adgang::Endre);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0]["id"], "sheet.flange");
        assert!(k.finn("flange", 5, Adgang::Les).is_empty());
    }
}
