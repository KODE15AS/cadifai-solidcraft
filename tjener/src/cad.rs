//! SolidCraft på tjeneren (`solidcraft-cli`, uten skjerm), og kontrollen
//! av STEP-filer med OpenCascade.
//!
//! `solidcraft-cli` er motoren bak verktøyene til hugren, bildene til den
//! visuelle diffen og eksporten. Den er aldri åpen for hugren direkte.
//! Hvert kall går i sin egen mappe under `/data/tmp`, som ryddes etterpå,
//! og har en frist. Bildene tegnes på CPU (`SOLIDCRAFT_GPU=cpu`): det tar
//! rundt 0,1 sekund, og containeren trenger ikke GPU.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use anyhow::{anyhow, bail, Context};
use serde_json::{json, Map, Value};

use crate::Oppsett;

pub struct Cad {
    cli: PathBuf,
    occt: PathBuf,
    tmp: PathBuf,
    samtidig: tokio::sync::Semaphore,
}

/// En mappe som slettes når arbeidet er ferdig.
struct Mappe(PathBuf);

impl Drop for Mappe {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct Ut {
    pub kode: i32,
    pub ut: String,
    pub feil: String,
}

/// Hvor bildet tas fra.
#[derive(Clone, Debug)]
pub enum Kamera {
    /// En av visningene til SolidCraft, tilpasset modellen.
    Visning(String),
    /// Et fast kamera, så to revisjoner tegnes fra samme sted.
    Fast { maal: [f64; 3], yaw: f64, pitch: f64, avstand: f64 },
}

pub const VISNINGER: [&str; 7] = ["iso", "front", "back", "top", "bottom", "left", "right"];

impl Kamera {
    /// En kort tekst som skiller to kameraer, til navnet på bildefila.
    pub fn nokkel(&self) -> String {
        match self {
            Kamera::Visning(v) => v.clone(),
            Kamera::Fast { maal, yaw, pitch, avstand } => format!("k{:.3}_{:.3}_{:.3}_{:.3}_{:.3}_{:.3}", maal[0], maal[1], maal[2], yaw, pitch, avstand),
        }
    }
}

/// Yttergrensene til alle kroppene i en måling (`eval`).
pub fn grenser(maal: &Value) -> Option<([f64; 3], [f64; 3])> {
    let mut ut: Option<([f64; 3], [f64; 3])> = None;
    for k in maal["bodies"].as_array()? {
        let les = |n: &str| -> Option<[f64; 3]> {
            let a = k["bbox"][n].as_array()?;
            Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
        };
        let (Some(mi), Some(ma)) = (les("min"), les("max")) else { continue };
        ut = Some(match ut {
            None => (mi, ma),
            Some((a, b)) => ([a[0].min(mi[0]), a[1].min(mi[1]), a[2].min(mi[2])], [b[0].max(ma[0]), b[1].max(ma[1]), b[2].max(ma[2])]),
        });
    }
    ut
}

/// Ett kamera som rommer begge modellene, sett skrått forfra. Bildet er
/// ortografisk og 0,8 × avstanden høyt (`docs/mcp.md` i SolidCraft).
pub fn felles_kamera(a: &Value, b: &Value) -> Kamera {
    let (mi, ma) = match (grenser(a), grenser(b)) {
        (Some((a0, a1)), Some((b0, b1))) => ([a0[0].min(b0[0]), a0[1].min(b0[1]), a0[2].min(b0[2])], [a1[0].max(b1[0]), a1[1].max(b1[1]), a1[2].max(b1[2])]),
        (Some(x), None) | (None, Some(x)) => x,
        (None, None) => return Kamera::Visning("iso".into()),
    };
    let diag = ((ma[0] - mi[0]).powi(2) + (ma[1] - mi[1]).powi(2) + (ma[2] - mi[2]).powi(2)).sqrt();
    Kamera::Fast {
        maal: [(mi[0] + ma[0]) / 2.0, (mi[1] + ma[1]) / 2.0, (mi[2] + ma[2]) / 2.0],
        yaw: -std::f64::consts::FRAC_PI_4,
        pitch: std::f64::consts::FRAC_PI_6,
        avstand: (diag * 1.4).max(5.0),
    }
}

/// Navnet på designet, slik det står i fila.
pub fn les_navn(design: &[u8]) -> Option<String> {
    serde_json::from_slice::<Value>(design).ok()?["name"].as_str().map(String::from)
}

/// Setter navnet på designet tilbake. `solidcraft-cli` gir designet navn
/// etter fila det lagres i, og det ville stått som en endring i hver diff.
/// Bare linja med navnet byttes, så resten av fila står som SolidCraft
/// skrev den.
pub fn sett_navn(design: &[u8], navn: &str) -> Vec<u8> {
    let Ok(tekst) = std::str::from_utf8(design) else { return design.to_vec() };
    let ny = format!("  \"name\": {},", Value::String(navn.to_string()));
    let mut ut = String::with_capacity(tekst.len() + navn.len());
    let mut byttet = false;
    for (nr, linje) in tekst.split_inclusive('\n').enumerate() {
        if !byttet && nr < 8 && linje.starts_with("  \"name\": ") && linje.trim_end().ends_with(',') {
            ut.push_str(&ny);
            ut.push('\n');
            byttet = true;
        } else {
            ut.push_str(linje);
        }
    }
    ut.into_bytes()
}

/// Et filnavn av navnet på prosjektet: STEP-fila får navnet sitt derfra.
pub fn filnavn(navn: &str) -> String {
    let mut ut = String::new();
    for c in navn.trim().chars() {
        match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' => ut.push(c),
            'æ' | 'ä' => ut.push_str("ae"),
            'ø' | 'ö' => ut.push_str("oe"),
            'å' => ut.push_str("aa"),
            'Æ' | 'Ä' => ut.push_str("Ae"),
            'Ø' | 'Ö' => ut.push_str("Oe"),
            'Å' => ut.push_str("Aa"),
            ' ' | '.' | '/' if !ut.ends_with('-') && !ut.is_empty() => ut.push('-'),
            _ => {}
        }
    }
    let ut = ut.trim_matches('-').chars().take(60).collect::<String>();
    if ut.is_empty() {
        "design".into()
    } else {
        ut
    }
}

impl Cad {
    pub fn ny(o: &Oppsett) -> Cad {
        Cad { cli: o.sc_cli.clone(), occt: o.occt.clone(), tmp: o.data.join("tmp"), samtidig: tokio::sync::Semaphore::new(4) }
    }

    fn mappe(&self) -> anyhow::Result<Mappe> {
        let sti = self.tmp.join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&sti)?;
        Ok(Mappe(sti))
    }

    async fn kjor(&self, program: &Path, args: &[&str], mappe: &Path, frist: Duration) -> anyhow::Result<Ut> {
        let _plass = self.samtidig.acquire().await?;
        let barn = tokio::process::Command::new(program)
            .args(args)
            .current_dir(mappe)
            .env_clear()
            .env("PATH", "/usr/local/bin:/usr/bin:/bin")
            .env("HOME", mappe)
            .env("XDG_CONFIG_HOME", mappe.join(".config"))
            .env("XDG_CACHE_HOME", mappe.join(".cache"))
            .env("XDG_DATA_HOME", mappe.join(".local"))
            .env("LC_ALL", "C.UTF-8")
            .env("SOLIDCRAFT_GPU", "cpu")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("{} startet ikke", program.display()))?;
        let ut = tokio::time::timeout(frist, barn.wait_with_output()).await.map_err(|_| anyhow!("Beregningen tok mer enn {} sekunder og ble stoppet.", frist.as_secs()))??;
        Ok(Ut { kode: ut.status.code().unwrap_or(-1), ut: String::from_utf8_lossy(&ut.stdout).into_owned(), feil: String::from_utf8_lossy(&ut.stderr).trim().to_string() })
    }

    async fn cli(&self, args: &[&str], mappe: &Path, frist: u64) -> anyhow::Result<Ut> {
        self.kjor(&self.cli, args, mappe, Duration::from_secs(frist)).await
    }

    /// Feilen fra `solidcraft-cli`, uten advarselen om CPU-tegningen.
    fn feiltekst(ut: &Ut) -> String {
        let linjer: Vec<&str> = ut.feil.lines().filter(|l| !l.starts_with("warning: drawn by the CPU rasterizer")).collect();
        let t = linjer.join("\n").trim().trim_start_matches("error: ").to_string();
        if t.is_empty() {
            format!("solidcraft-cli avsluttet med kode {}", ut.kode)
        } else {
            t.chars().take(2000).collect()
        }
    }

    /// Måler designet: kroppene med volum, areal og yttergrenser,
    /// parameterne og stegene i tidslinjen med eventuelle feil.
    pub async fn maal(&self, design: &[u8]) -> anyhow::Result<Value> {
        let m = self.mappe()?;
        tokio::fs::write(m.0.join("design.json"), design).await?;
        let ut = self.cli(&["eval", "--in", "design.json", "--json-out", "maal.json", "--quiet", "--allow-errors"], &m.0, 120).await?;
        let tekst = tokio::fs::read(m.0.join("maal.json")).await.map_err(|_| anyhow!("{}", Self::feiltekst(&ut)))?;
        Ok(serde_json::from_slice(&tekst)?)
    }

    /// Alle parameterne i designet: de brukeren har gitt navn, og målene
    /// i hvert steg (`d1`, `d2`, …).
    pub async fn parametre(&self, design: &[u8]) -> anyhow::Result<Vec<Value>> {
        let m = self.mappe()?;
        tokio::fs::write(m.0.join("design.json"), design).await?;
        let ut = self.cli(&["exec", "--in", "design.json", "parameters.list"], &m.0, 60).await?;
        if ut.kode != 0 {
            bail!("{}", Self::feiltekst(&ut));
        }
        let svar: Value = serde_json::from_str(&ut.ut)?;
        Ok(svar["parameters"].as_array().cloned().unwrap_or_default())
    }

    /// Endrer parametere og regner designet på nytt. Gir det nye designet
    /// og svaret fra SolidCraft. `Err(tekst)` når et uttrykk er ugyldig
    /// eller et steg feiler etter endringen: da er ingenting endret.
    pub async fn endre(&self, design: &[u8], endringer: &Map<String, Value>) -> anyhow::Result<Result<(Vec<u8>, Value), String>> {
        let m = self.mappe()?;
        tokio::fs::write(m.0.join("design.json"), design).await?;
        let param = json!({ "changes": endringer }).to_string();
        let ut = self.cli(&["exec", "--in", "design.json", "--save", "ny.json", "parameters.change", &param], &m.0, 120).await?;
        if ut.kode != 0 {
            return Ok(Err(Self::feiltekst(&ut)));
        }
        let svar: Value = serde_json::from_str(&ut.ut).unwrap_or(Value::Null);
        if let Some(feil) = svar["errors"].as_array().filter(|f| !f.is_empty()) {
            return Ok(Err(format!("Steg i tidslinjen feiler etter endringen: {}", Value::Array(feil.clone()))));
        }
        let ny = tokio::fs::read(m.0.join("ny.json")).await.context("solidcraft-cli lagret ikke designet")?;
        let ny = match les_navn(design) {
            Some(navn) => sett_navn(&ny, &navn),
            None => ny,
        };
        Ok(Ok((ny, svar)))
    }

    /// Et bilde (PNG) av designet.
    pub async fn bilde(&self, design: &[u8], kamera: &Kamera, bredde: u32, hoyde: u32) -> anyhow::Result<Vec<u8>> {
        let m = self.mappe()?;
        tokio::fs::write(m.0.join("design.json"), design).await?;
        let (b, h) = (bredde.to_string(), hoyde.to_string());
        let mut args = vec!["snapshot", "--in", "design.json", "--out", "bilde.png", "--width", &b, "--height", &h];
        let kam;
        match kamera {
            Kamera::Visning(v) => {
                args.push("--view");
                args.push(if VISNINGER.contains(&v.as_str()) { v.as_str() } else { "iso" });
            }
            Kamera::Fast { maal, yaw, pitch, avstand } => {
                kam = json!({ "target": maal, "yaw": yaw, "pitch": pitch, "distance": avstand }).to_string();
                args.push("--camera");
                args.push(&kam);
            }
        }
        let ut = self.cli(&args, &m.0, 120).await?;
        tokio::fs::read(m.0.join("bilde.png")).await.map_err(|_| anyhow!("{}", Self::feiltekst(&ut)))
    }

    /// Eksporterer designet som STEP (AP242).
    pub async fn step(&self, design: &[u8], navn: &str) -> anyhow::Result<Vec<u8>> {
        let m = self.mappe()?;
        let stamme = filnavn(navn);
        let (inn, ut_fil) = (format!("{stamme}.json"), format!("{stamme}.step"));
        tokio::fs::write(m.0.join(&inn), design).await?;
        let ut = self.cli(&["run", "--in", &inn, "--out", &ut_fil, "--quiet"], &m.0, 300).await?;
        if ut.kode != 0 {
            bail!("{}", Self::feiltekst(&ut));
        }
        tokio::fs::read(m.0.join(&ut_fil)).await.map_err(|_| anyhow!("{}", Self::feiltekst(&ut)))
    }

    /// Leser STEP-fila med OpenCascade og kontrollerer geometrien.
    /// Svaret er det `occt-kontroll` skriver (`occt/occt-kontroll.cpp`).
    pub async fn kontroller_step(&self, step: &[u8]) -> anyhow::Result<Value> {
        let m = self.mappe()?;
        tokio::fs::write(m.0.join("del.step"), step).await?;
        let ut = self.kjor(&self.occt, &["del.step"], &m.0, Duration::from_secs(300)).await?;
        serde_json::from_str(ut.ut.trim()).map_err(|_| anyhow!("OpenCascade ga ikke noe svar (kode {}): {}", ut.kode, ut.feil.chars().take(500).collect::<String>()))
    }
}

/// Dommen over en STEP-eksport: det OpenCascade fant, holdt opp mot det
/// SolidCraft selv målte. Fila er produksjonsklar når OpenCascade leser
/// den, formen er gyldig, det er like mange lukkede legemer som i
/// designet, og volumet stemmer innenfor 0,1 %.
pub fn dom(occt: &Value, maal: &Value) -> (bool, Value) {
    let mut avvik: Vec<String> = Vec::new();
    let lest = occt["lest"].as_bool().unwrap_or(false);
    if !lest {
        avvik.push(format!("OpenCascade kunne ikke lese fila: {}", occt["feil"].as_str().unwrap_or("ukjent feil")));
    }
    let kropper = maal["body_count"].as_i64().unwrap_or(0);
    let solider = occt["solider"].as_i64().unwrap_or(0);
    let volum_sc = maal["total"]["volume_mm3"].as_f64().unwrap_or(0.0);
    let volum_occt = occt["volum_mm3"].as_f64().unwrap_or(0.0);
    let mut volumavvik = None;
    if lest {
        if kropper == 0 {
            avvik.push("Designet har ingen legemer.".into());
        }
        if !occt["gyldig"].as_bool().unwrap_or(false) {
            avvik.push("Formen er ikke gyldig (BRepCheck).".into());
        }
        if solider != kropper {
            avvik.push(format!("Fila har {solider} legemer, designet har {kropper}."));
        }
        let aapne = occt["aapne_skall"].as_i64().unwrap_or(0);
        if aapne > 0 {
            avvik.push(format!("{aapne} skall er ikke lukket."));
        }
        if volum_sc > 0.0 {
            let prosent = (volum_occt - volum_sc).abs() / volum_sc * 100.0;
            volumavvik = Some(prosent);
            if prosent > 0.1 {
                avvik.push(format!("Volumet avviker {prosent:.3} % fra det SolidCraft målte."));
            }
        } else if kropper > 0 {
            avvik.push("SolidCraft målte ikke noe volum.".into());
        }
        let feilsteg: Vec<&str> = maal["timeline"].as_array().map(|t| t.iter().filter(|s| !s["error"].is_null()).filter_map(|s| s["name"].as_str()).collect()).unwrap_or_default();
        if !feilsteg.is_empty() {
            avvik.push(format!("Steg i tidslinjen feiler: {}.", feilsteg.join(", ")));
        }
    }
    let klar = avvik.is_empty();
    (
        klar,
        json!({
            "produksjonsklar": klar,
            "avvik": avvik,
            "occt": occt,
            "solidcraft": { "legemer": kropper, "volum_mm3": volum_sc, "areal_mm2": maal["total"]["area_mm2"] },
            "volumavvik_prosent": volumavvik,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navnet_settes_tilbake_uten_aa_rore_resten() {
        let design = b"{\n  \"format\": \"solidcraft/105\",\n  \"name\": \"ny\",\n  \"units\": \"mm\",\n  \"features\": [\n    {\n      \"name\": \"Box1\"\n    }\n  ]\n}\n";
        let ut = String::from_utf8(sett_navn(design, "Brakett \"A\"")).unwrap();
        assert!(ut.contains("  \"name\": \"Brakett \\\"A\\\"\",\n"));
        assert!(ut.contains("      \"name\": \"Box1\"\n"));
        assert_eq!(les_navn(ut.as_bytes()).unwrap(), "Brakett \"A\"");
        assert_eq!(ut.lines().count(), 10);
    }

    #[test]
    fn filnavn_er_trygge() {
        assert_eq!(filnavn("Brakett for føring / v2"), "Brakett-for-foering-v2");
        assert_eq!(filnavn("../../etc/passwd"), "etc-passwd");
        assert_eq!(filnavn("…"), "design");
    }

    #[test]
    fn felles_kamera_rommer_begge() {
        let a = json!({ "bodies": [ { "bbox": { "min": [0, 0, 0], "max": [60, 40, 10] } } ] });
        let b = json!({ "bodies": [ { "bbox": { "min": [0, 0, 0], "max": [120, 40, 10] } } ] });
        let Kamera::Fast { maal, avstand, .. } = felles_kamera(&a, &b) else { panic!() };
        assert_eq!(maal, [60.0, 20.0, 5.0]);
        assert!(avstand * 0.8 > 126.0);
        assert!(matches!(felles_kamera(&json!({ "bodies": [] }), &json!({})), Kamera::Visning(_)));
    }

    #[test]
    fn dommen_over_en_eksport() {
        let maal = json!({ "body_count": 1, "total": { "volume_mm3": 32000.0, "area_mm2": 8400.0 }, "timeline": [ { "name": "Box1", "error": null } ] });
        let god = json!({ "lest": true, "gyldig": true, "solider": 1, "aapne_skall": 0, "volum_mm3": 32000.01 });
        assert!(dom(&god, &maal).0);
        let aapen = json!({ "lest": true, "gyldig": true, "solider": 1, "aapne_skall": 1, "volum_mm3": 32000.0 });
        assert!(!dom(&aapen, &maal).0);
        let feil_volum = json!({ "lest": true, "gyldig": true, "solider": 1, "aapne_skall": 0, "volum_mm3": 31000.0 });
        let (klar, rapport) = dom(&feil_volum, &maal);
        assert!(!klar);
        assert!(rapport["avvik"][0].as_str().unwrap().contains("Volumet avviker"));
        assert!(!dom(&json!({ "lest": false, "feil": "tom fil" }), &maal).0);
        assert!(!dom(&god, &json!({ "body_count": 0, "total": { "volume_mm3": 0.0 } })).0);
    }
}
