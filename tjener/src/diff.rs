//! Tekstdiffen i ord: hvilke parametere og steg i tidslinjen som er
//! endret mellom to revisjoner av designet.
//!
//! Den fulle linjediffen kommer fra `git diff` (`git.rs`). Denne lista er
//! oppsummeringen over den, lest ut av JSON-en SolidCraft lagrer:
//! `params` (parameterne med navn) og `features` (stegene i tidslinjen).

use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Serialize, PartialEq)]
pub struct Endring {
    /// `parameter`, `steg` eller `annet`.
    pub slag: &'static str,
    /// `lagt_til`, `fjernet` eller `endret`.
    pub hva: &'static str,
    pub navn: String,
    /// Feltet i steget som er endret.
    pub felt: Option<String>,
    pub fra: Option<String>,
    pub til: Option<String>,
}

/// En verdi slik den vises i lista: tekst uten hermetegn, resten som JSON.
fn vis(v: &Value) -> String {
    let t = match v {
        Value::String(s) => s.clone(),
        Value::Null => "–".into(),
        annet => annet.to_string(),
    };
    if t.chars().count() > 160 {
        format!("{}…", t.chars().take(160).collect::<String>())
    } else {
        t
    }
}

fn etter_nokkel<'a>(liste: &'a Value, nokkel: &str) -> Vec<(String, &'a Value)> {
    liste
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    let n = &x[nokkel];
                    let n = n.as_str().map(String::from).or_else(|| n.as_i64().map(|i| i.to_string()))?;
                    Some((n, x))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn stegnavn(steg: &Value) -> String {
    let navn = steg["name"].as_str().unwrap_or("uten navn");
    match steg["type"].as_str() {
        Some(t) => format!("{navn} ({t})"),
        None => navn.to_string(),
    }
}

pub fn endringer(fra: &Value, til: &Value) -> Vec<Endring> {
    let mut ut = Vec::new();

    // Parameterne, etter navn.
    let (pa, pb) = (etter_nokkel(&fra["params"], "name"), etter_nokkel(&til["params"], "name"));
    for (navn, a) in &pa {
        match pb.iter().find(|(n, _)| n == navn) {
            None => ut.push(Endring { slag: "parameter", hva: "fjernet", navn: navn.clone(), felt: None, fra: Some(vis(&a["expr"])), til: None }),
            Some((_, b)) => {
                if a["expr"] != b["expr"] {
                    ut.push(Endring { slag: "parameter", hva: "endret", navn: navn.clone(), felt: None, fra: Some(vis(&a["expr"])), til: Some(vis(&b["expr"])) });
                }
                for felt in ["unit", "comment"] {
                    if a[felt] != b[felt] {
                        ut.push(Endring { slag: "parameter", hva: "endret", navn: navn.clone(), felt: Some(felt.into()), fra: Some(vis(&a[felt])), til: Some(vis(&b[felt])) });
                    }
                }
            }
        }
    }
    for (navn, b) in &pb {
        if !pa.iter().any(|(n, _)| n == navn) {
            ut.push(Endring { slag: "parameter", hva: "lagt_til", navn: navn.clone(), felt: None, fra: None, til: Some(vis(&b["expr"])) });
        }
    }

    // Stegene i tidslinjen, etter id.
    let (fa, fb) = (etter_nokkel(&fra["features"], "id"), etter_nokkel(&til["features"], "id"));
    for (id, a) in &fa {
        match fb.iter().find(|(n, _)| n == id) {
            None => ut.push(Endring { slag: "steg", hva: "fjernet", navn: stegnavn(a), felt: None, fra: None, til: None }),
            Some((_, b)) => {
                let nokler: BTreeSet<&String> = a.as_object().into_iter().chain(b.as_object()).flat_map(|o| o.keys()).collect();
                for k in nokler {
                    if a[k.as_str()] != b[k.as_str()] {
                        ut.push(Endring { slag: "steg", hva: "endret", navn: stegnavn(b), felt: Some(k.clone()), fra: Some(vis(&a[k.as_str()])), til: Some(vis(&b[k.as_str()])) });
                    }
                }
            }
        }
    }
    for (id, b) in &fb {
        if !fa.iter().any(|(n, _)| n == id) {
            ut.push(Endring { slag: "steg", hva: "lagt_til", navn: stegnavn(b), felt: None, fra: None, til: None });
        }
    }
    let felles = |liste: &[(String, &Value)], andre: &[(String, &Value)]| -> Vec<String> { liste.iter().filter(|(n, _)| andre.iter().any(|(m, _)| m == n)).map(|(n, _)| n.clone()).collect() };
    if felles(&fa, &fb) != felles(&fb, &fa) {
        ut.push(Endring { slag: "steg", hva: "endret", navn: "Tidslinjen".into(), felt: Some("rekkefølge".into()), fra: None, til: None });
    }

    // Resten av fila.
    let tellere = ["format", "params", "features", "next_id", "next_component_color_index"];
    let nokler: BTreeSet<&String> = fra.as_object().into_iter().chain(til.as_object()).flat_map(|o| o.keys()).collect();
    for k in nokler {
        if tellere.contains(&k.as_str()) || fra[k.as_str()] == til[k.as_str()] {
            continue;
        }
        let enkel = |v: &Value| v.is_string() || v.is_number() || v.is_boolean() || v.is_null();
        let (a, b) = (&fra[k.as_str()], &til[k.as_str()]);
        let (f, t) = if enkel(a) && enkel(b) { (Some(vis(a)), Some(vis(b))) } else { (None, None) };
        ut.push(Endring { slag: "annet", hva: "endret", navn: k.clone(), felt: None, fra: f, til: t });
    }
    ut
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn design(lengde: &str, ekstra: Value) -> Value {
        let mut steg = vec![json!({ "id": 1, "name": "Box1", "type": "box", "length": "lengde", "height": "10", "suppressed": false })];
        if !ekstra.is_null() {
            steg.push(ekstra);
        }
        json!({ "format": "solidcraft/105", "name": "Brakett", "units": "mm",
            "params": [ { "name": "lengde", "expr": lengde, "unit": "mm" } ], "features": steg, "next_id": 3 })
    }

    #[test]
    fn like_design_har_ingen_endringer() {
        assert!(endringer(&design("60 mm", Value::Null), &design("60 mm", Value::Null)).is_empty());
    }

    #[test]
    fn endret_parameter() {
        let e = endringer(&design("60 mm", Value::Null), &design("80 mm", Value::Null));
        assert_eq!(e, vec![Endring { slag: "parameter", hva: "endret", navn: "lengde".into(), felt: None, fra: Some("60 mm".into()), til: Some("80 mm".into()) }]);
    }

    #[test]
    fn nytt_og_fjernet_steg() {
        let hull = json!({ "id": 2, "name": "Hole1", "type": "hole" });
        let e = endringer(&design("60 mm", Value::Null), &design("60 mm", hull.clone()));
        assert_eq!(e.len(), 1);
        assert_eq!((e[0].slag, e[0].hva, e[0].navn.as_str()), ("steg", "lagt_til", "Hole1 (hole)"));
        let e = endringer(&design("60 mm", hull), &design("60 mm", Value::Null));
        assert_eq!((e[0].slag, e[0].hva), ("steg", "fjernet"));
    }

    #[test]
    fn endret_felt_i_et_steg_og_parametere_som_kommer_og_gaar() {
        let mut a = design("60 mm", Value::Null);
        let mut b = design("60 mm", Value::Null);
        b["features"][0]["height"] = json!("12");
        b["features"][0]["suppressed"] = json!(true);
        a["params"].as_array_mut().unwrap().push(json!({ "name": "gammel", "expr": "1 mm" }));
        b["params"].as_array_mut().unwrap().push(json!({ "name": "ny", "expr": "2 mm" }));
        b["units"] = json!("in");
        let e = endringer(&a, &b);
        let finn = |slag: &str, hva: &str| e.iter().filter(|x| x.slag == slag && x.hva == hva).collect::<Vec<_>>();
        assert_eq!(finn("parameter", "fjernet")[0].navn, "gammel");
        assert_eq!(finn("parameter", "lagt_til")[0].til.as_deref(), Some("2 mm"));
        let steg = finn("steg", "endret");
        assert_eq!(steg.len(), 2);
        assert!(steg.iter().any(|s| s.felt.as_deref() == Some("height") && s.fra.as_deref() == Some("10") && s.til.as_deref() == Some("12")));
        assert_eq!(finn("annet", "endret")[0].navn, "units");
    }
}
