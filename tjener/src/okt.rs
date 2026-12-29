//! Øktene: én code-server med Zoo Code per innlogget kontakt i et firma.
//!
//! Her lages alt Zoo Code leser (modellprofilene, modusene, reglene og
//! MCP-oppsettet) av fasiten `hugr/agenter.json`. Forelderen
//! (`forelder.rs`) starter prosessen.
//!
//! Hver økt har et tilfeldig merke. Det står i adressene Zoo Code får, og
//! er det tjeneren kjenner igjen kallene derfra på: det gir firmaet,
//! personen og fanen.
//!
//! Mappene til en økt eies av kontakten. Tjeneren regner derfor alt som
//! ligger der, som usikkert: en fil leses bare når kontakten selv eier
//! den (`les_eid`), og en sokkel brukes bare når kontakten selv lytter på
//! den (`koble`). Ellers kunne en symlenke ført til en annen kontakt.

use std::{
    collections::{BTreeMap, HashMap},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use anyhow::{anyhow, bail, ensure, Context};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::RngCore;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
};
use uuid::Uuid;

use crate::{
    bro::Bro,
    db,
    forelder::{self, Bestilling, Mapper, Oppsett},
    innlogging::Person,
    verktoy, App,
};

/// Modusene Zoo Code har fra før. De har terminal og filer, og skrives
/// derfor over med moduser uten verktøy.
const INNEBYGDE: [&str; 5] = ["code", "architect", "ask", "debug", "orchestrator"];
/// Nøkkelen Zoo Code sender. Den ekte legges på av `proxy::opper`.
const NOKKEL_UTEN_VERDI: &str = "legges-paa-av-tjeneren";
/// Flaten spør broen hele tiden mens den er åpen. Har den vært borte så
/// lenge, stoppes økten. Da brytes også et vindu som sto igjen etter at
/// innloggingen gikk ut.
const STILLE: Duration = Duration::from_secs(300);

#[derive(Deserialize, Clone)]
pub struct Modell {
    pub kontekst: u64,
    pub maks_ut: u64,
    pub bilder: bool,
    pub merker_mellomlager: bool,
}

#[derive(Deserialize, Clone)]
pub struct Agent {
    pub modus: String,
    pub navn: String,
    pub modell: String,
    pub tenkenivaa: String,
    /// MCP-tjeneren agenten får. Den avgjør hva agenten kan.
    pub tjener: String,
    pub gjor: String,
    pub rolle: String,
}

#[derive(Deserialize, Clone)]
pub struct Fasit {
    pub dirigent: String,
    pub modeller: BTreeMap<String, Modell>,
    pub tak_kall: u32,
    pub agenter: Vec<Agent>,
}

impl Fasit {
    pub fn les(hugr: &Path) -> anyhow::Result<Fasit> {
        let sti = hugr.join("agenter.json");
        let f: Fasit = serde_json::from_slice(&std::fs::read(&sti).with_context(|| sti.display().to_string())?)?;
        ensure!(f.agenter.iter().any(|a| a.modus == f.dirigent), "dirigenten finnes ikke blant agentene");
        for a in &f.agenter {
            ensure!(f.modeller.contains_key(&a.modell), "{}: modellen {} står ikke under modeller", a.modus, a.modell);
            ensure!(verktoy::TJENERE.contains(&a.tjener.as_str()), "{}: MCP-tjeneren {} finnes ikke", a.modus, a.tjener);
            ensure!(!INNEBYGDE.contains(&a.modus.as_str()), "{} er navnet på en innebygd modus", a.modus);
        }
        Ok(f)
    }
}

/// Prosjektet kontakten har åpent i flaten.
#[derive(Clone)]
pub struct Aapent {
    pub id: Uuid,
    pub navn: String,
}

pub struct Okt {
    pub merke: String,
    pub uid: u32,
    pub firma: i64,
    pub kontakt: String,
    pub navn: String,
    pub mapper: Mapper,
    pub prosjekt: Mutex<Option<Aapent>>,
    pub bro: Bro,
    sist: Mutex<Instant>,
}

impl Okt {
    pub fn rort(&self) {
        *self.sist.lock().unwrap() = Instant::now();
    }

    /// Kobler til code-serveren. Kontakten eier mappen med sokkelen og
    /// kan bytte den ut, så den som lytter, må være kontakten selv.
    pub async fn koble(&self) -> anyhow::Result<UnixStream> {
        let s = UnixStream::connect(self.mapper.kjor.join("cs.sock")).await?;
        let eier = s.peer_cred()?.uid();
        ensure!(eier == self.uid, "sokkelen til {} eies av {eier}", self.uid);
        Ok(s)
    }

    pub fn les(&self, sti: &Path, maks: u64) -> anyhow::Result<Vec<u8>> {
        les_eid(sti, self.uid, maks)
    }

    /// Ber utvidelsen gjøre noe i Zoo Code. `None` når ikke noe vindu tok
    /// kommandoen: da er den fjernet, så den ikke utføres senere.
    pub async fn kommando(&self, k: Value, vent: Duration) -> Option<Value> {
        let mappe = self.mapper.bro.join("kommando");
        let navn = format!("{:020}-{}", chrono::Utc::now().timestamp_nanos_opt()?, Uuid::new_v4());
        let fil = mappe.join(format!("{navn}.json"));
        let svar = mappe.join(format!("{navn}.svar"));
        // Skrives under et annet navn først, så den aldri leses halv.
        // `create_new` følger ikke en symlenke.
        let halv = mappe.join(format!("{navn}.ny"));
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o644).open(&halv).ok()?;
        f.write_all(k.to_string().as_bytes()).ok()?;
        std::fs::rename(&halv, &fil).ok()?;
        let frist = Instant::now() + vent;
        loop {
            if let Ok(t) = self.les(&svar, 256 * 1024) {
                let _ = std::fs::remove_file(&svar);
                return serde_json::from_slice(&t).ok();
            }
            let naa = Instant::now();
            if naa >= frist && (std::fs::remove_file(&fil).is_ok() || naa >= frist + Duration::from_secs(22)) {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

/// Leser en fil i en mappe en kontakt eier. Fila må være en vanlig fil
/// kontakten selv eier. Det sjekkes på den åpne fila, så den kan ikke
/// byttes ut imellom, og `O_NONBLOCK` gjør at et rør ikke henger tjeneren.
pub fn les_eid(sti: &Path, uid: u32, maks: u64) -> anyhow::Result<Vec<u8>> {
    let f = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC).open(sti)?;
    let m = f.metadata()?;
    ensure!(m.is_file() && m.uid() == uid, "{} er ikke kontaktens egen fil", sti.display());
    ensure!(m.len() <= maks, "{} er for stor", sti.display());
    let mut ut = Vec::new();
    f.take(maks).read_to_end(&mut ut)?;
    Ok(ut)
}

pub struct Okter {
    /// Linjen til forelderen. `None` når øktene ikke kan startes trygt.
    linje: Option<tokio::sync::Mutex<BufReader<UnixStream>>>,
    alle: Mutex<HashMap<String, Arc<Okt>>>,
    maks: usize,
}

impl Okter {
    pub fn ny(linje: Option<std::os::unix::net::UnixStream>, maks: usize) -> anyhow::Result<Okter> {
        let linje = match linje {
            Some(l) => {
                l.set_nonblocking(true)?;
                Some(tokio::sync::Mutex::new(BufReader::new(UnixStream::from_std(l)?)))
            }
            None => None,
        };
        Ok(Okter { linje, alle: Mutex::new(HashMap::new()), maks })
    }

    pub fn klar(&self) -> bool {
        self.linje.is_some()
    }

    pub fn med_merke(&self, merke: &str) -> Option<Arc<Okt>> {
        self.alle.lock().unwrap().get(merke).cloned()
    }

    pub fn alle(&self) -> Vec<Arc<Okt>> {
        self.alle.lock().unwrap().values().cloned().collect()
    }

    pub fn til(&self, p: &Person) -> Option<Arc<Okt>> {
        let firma = p.firma.as_ref()?.id;
        self.alle.lock().unwrap().values().find(|o| o.firma == firma && o.kontakt == p.id).cloned()
    }

    async fn be(linje: &mut BufReader<UnixStream>, b: &Bestilling) -> anyhow::Result<String> {
        let mut tekst = serde_json::to_vec(b)?;
        tekst.push(b'\n');
        linje.get_mut().write_all(&tekst).await?;
        let mut svar = String::new();
        ensure!(linje.read_line(&mut svar).await? > 0, "forelderen svarte ikke");
        let svar: Value = serde_json::from_str(&svar)?;
        if svar["ok"] != true {
            bail!("{}", svar["feil"].as_str().unwrap_or("ukjent feil"));
        }
        Ok(svar["svar"].as_str().unwrap_or("").to_string())
    }

    /// Starter økten til personen, eller gir den som alt går. Går
    /// code-serveren ned, starter den igjen med det samme merket.
    pub async fn start(&self, app: &App, p: &Person) -> anyhow::Result<Arc<Okt>> {
        let linje = self.linje.as_ref().ok_or_else(|| anyhow!("Samtalen er ikke satt opp på tjeneren."))?;
        let firma = p.firma.as_ref().ok_or_else(|| anyhow!("Du er ikke knyttet til noe firma."))?.id;
        ensure!(forelder::gyldig_kontakt(&p.id), "Id-en fra Kontakter kan ikke brukes.");
        // Én om gangen, så to faner ikke starter hver sin.
        let mut linje = linje.lock().await;
        let (okt, ny) = match self.til(p) {
            Some(o) => (o, false),
            None => {
                ensure!(self.alle.lock().unwrap().len() < self.maks, "Det er for mange samtaler åpne akkurat nå. Prøv igjen om noen minutter.");
                let uid = db::kontakt_bruker(&app.db, firma, &p.id, forelder::FORSTE_UID, forelder::SISTE_UID).await?;
                let mut b = [0u8; 32];
                rand::rng().fill_bytes(&mut b);
                let o = Arc::new(Okt {
                    merke: URL_SAFE_NO_PAD.encode(b),
                    uid,
                    firma,
                    kontakt: p.id.clone(),
                    navn: p.visningsnavn(),
                    mapper: forelder::mapper(uid, firma, &p.id),
                    prosjekt: Mutex::new(None),
                    bro: Bro::default(),
                    sist: Mutex::new(Instant::now()),
                });
                (o, true)
            }
        };
        okt.rort();
        let b = Bestilling::Start { uid: okt.uid, firma, kontakt: okt.kontakt.clone(), oppsett: oppsett(app, &okt)? };
        let svar = Self::be(&mut linje, &b).await?;
        if ny {
            self.alle.lock().unwrap().insert(okt.merke.clone(), okt.clone());
        }
        if svar == "startet" {
            eprintln!("Økt: {} ({}) i firma {firma} har fått samtalen sin (bruker {}).", okt.navn, okt.kontakt, okt.uid);
        }
        Ok(okt)
    }

    async fn stopp(&self, okt: &Okt) {
        let Some(linje) = &self.linje else { return };
        let mut linje = linje.lock().await;
        // Kan ha blitt brukt igjen mens vi ventet på linjen.
        if okt.sist.lock().unwrap().elapsed() < STILLE {
            return;
        }
        self.alle.lock().unwrap().remove(&okt.merke);
        match Self::be(&mut linje, &Bestilling::Stopp { uid: okt.uid }).await {
            Ok(_) => eprintln!("Økt: samtalen til {} ({}) er stoppet.", okt.navn, okt.kontakt),
            Err(e) => eprintln!("Økt: samtalen til {} ble ikke stoppet: {e:#}", okt.kontakt),
        }
    }

    /// Stopper øktene til dem som har gått.
    pub async fn rydd(&self) {
        let gamle: Vec<Arc<Okt>> = self.alle.lock().unwrap().values().filter(|o| o.sist.lock().unwrap().elapsed() >= STILLE).cloned().collect();
        for o in gamle {
            self.stopp(&o).await;
        }
    }
}

fn profil(app: &App, merke: &str, a: &Agent) -> Value {
    let m = &app.fasit.modeller[&a.modell];
    let mut info = json!({
        "maxTokens": m.maks_ut,
        "contextWindow": m.kontekst,
        "supportsImages": m.bilder,
        // Bare Anthropic trenger merket for gjenbruk av det som er sendt før.
        "supportsPromptCache": m.merker_mellomlager,
    });
    let mut p = json!({
        "apiProvider": "openai",
        "openAiBaseUrl": format!("http://127.0.0.1:{}/intern/opper/{merke}", app.o.port),
        "openAiApiKey": NOKKEL_UTEN_VERDI,
        "openAiModelId": a.modell,
        "diffEnabled": false,
        "consecutiveMistakeLimit": 3,
        "id": format!("cadifai-{}", a.modus),
    });
    if !a.tenkenivaa.is_empty() {
        info["supportsReasoningEffort"] = json!(true);
        info["reasoningEffort"] = json!(a.tenkenivaa);
        p["enableReasoningEffort"] = json!(true);
        p["reasoningEffort"] = json!(a.tenkenivaa);
    }
    p["openAiCustomModelInfo"] = info;
    p
}

/// Én modus per agent, og en tom for hver av dem Zoo Code har fra før. En
/// egen modus med samme navn erstatter den innebygde.
pub fn moduser(f: &Fasit) -> Vec<Value> {
    let mut ut: Vec<Value> = f
        .agenter
        .iter()
        .map(|a| {
            json!({
                "slug": a.modus,
                "name": a.navn,
                "roleDefinition": a.rolle,
                "whenToUse": a.gjor,
                "description": a.gjor,
                "groups": ["mcp"],
                "allowedMcpServers": [a.tjener],
                "source": "global",
            })
        })
        .collect();
    for slug in INNEBYGDE {
        ut.push(json!({
            "slug": slug,
            "name": format!("Ikke i bruk ({slug})"),
            "roleDefinition": "Denne modusen er ikke i bruk i Cadifai 3D-CAD. Si til kunden at agenten velges med knappene over skrivefeltet, og gjør ingenting annet.",
            "whenToUse": "Aldri. Modusen er ikke i bruk.",
            "description": "Ikke i bruk.",
            "groups": [],
            "allowedMcpServers": [],
            "source": "global",
        }));
    }
    ut
}

fn zoo_innstillinger(app: &App, merke: &str) -> Value {
    let f = &app.fasit;
    let mut profiler = Map::new();
    let mut kobling = Map::new();
    for modus in INNEBYGDE {
        kobling.insert(modus.into(), json!(format!("cadifai-{}", f.dirigent)));
    }
    for a in &f.agenter {
        profiler.insert(a.modus.clone(), profil(app, merke, a));
        kobling.insert(a.modus.clone(), json!(format!("cadifai-{}", a.modus)));
    }
    let mut globalt = json!({
        "mode": f.dirigent,
        "telemetrySetting": "disabled",
        "customModes": moduser(f),
        // Bare MCP-verktøyene godkjennes uten spørsmål. Ingen modus har
        // filer eller terminal, og skulle Zoo Code be om det, er svaret nei.
        "autoApprovalEnabled": true,
        "alwaysAllowReadOnly": false,
        "alwaysAllowReadOnlyOutsideWorkspace": false,
        "alwaysAllowWrite": false,
        "alwaysAllowWriteOutsideWorkspace": false,
        "alwaysAllowWriteProtected": false,
        "alwaysAllowExecute": false,
        "allowedCommands": [],
        "deniedCommands": ["*"],
        "alwaysDenyUnapprovedCommands": true,
        "alwaysAllowMcp": true,
        "mcpEnabled": true,
        "alwaysAllowSubtasks": true,
        "alwaysAllowModeSwitch": true,
        // Et spørsmål til kunden skal vente på kunden.
        "alwaysAllowFollowupQuestions": false,
        "allowedMaxRequests": f.tak_kall,
        "enableCheckpoints": false,
        "experiments": { "preventFocusDisruption": true },
    });
    // Uten id-en dekker kunngjøringen til Zoo Code hele samtalen.
    if let Some(id) = std::fs::read(&app.o.zoo_fil).ok().and_then(|t| serde_json::from_slice::<Value>(&t).ok()).and_then(|v| v["kunngjoring"].as_str().map(String::from)) {
        globalt["lastShownAnnouncementId"] = json!(id);
    }
    json!({
        "providerProfiles": { "currentApiConfigName": f.dirigent, "apiConfigs": profiler, "modeApiConfigs": kobling },
        "globalSettings": globalt,
    })
}

fn bruker_innstillinger(m: &Mapper) -> Value {
    json!({
        // Blankt UI: bare samtalen vises.
        "workbench.activityBar.location": "hidden",
        "workbench.statusBar.visible": false,
        "workbench.editor.showTabs": "none",
        "workbench.editor.editorActionsLocation": "hidden",
        "window.menuBarVisibility": "hidden",
        "workbench.tips.enabled": false,
        "workbench.layoutControl.enabled": false,
        "window.commandCenter": false,
        "workbench.startupEditor": "none",
        // Fargene i Cadify web-profil (norm «web-profil»).
        "workbench.colorTheme": "Default Light Modern",
        "workbench.colorCustomizations": {
            "focusBorder": "#3E4958",
            "foreground": "#3E4958",
            "descriptionForeground": "#3E4958",
            "editor.background": "#FFFFFF",
            "sideBar.background": "#FFFFFF",
            "sideBar.foreground": "#3E4958",
            "input.background": "#FFFFFF",
            "input.foreground": "#00102E",
            "input.border": "#DBDBDB",
            "button.background": "#F05025",
            "button.foreground": "#FFFFFF",
            "button.hoverBackground": "#D8431B",
            "button.secondaryBackground": "#F4F5F7",
            "button.secondaryForeground": "#3E4958",
            "button.secondaryHoverBackground": "#DBDBDB",
            "textLink.foreground": "#F05025",
            "textLink.activeForeground": "#00102E",
            "progressBar.background": "#F05025",
            "badge.background": "#3E4958",
            "badge.foreground": "#FFFFFF",
            "list.hoverBackground": "#F4F5F7",
            "list.activeSelectionBackground": "#F4F5F7",
            "list.activeSelectionForeground": "#00102E",
            "widget.border": "#DBDBDB",
            "editorWidget.border": "#DBDBDB",
        },
        "security.workspace.trust.enabled": false,
        "telemetry.telemetryLevel": "off",
        "update.mode": "none",
        "extensions.ignoreRecommendations": true,
        "extensions.autoCheckUpdates": false,
        "chat.commandCenter.enabled": false,
        "chat.agent.enabled": false,
        "chat.disableAIFeatures": true,
        "github.gitAuthentication": false,
        "git.enabled": false,
        // Ingen terminal for menneskene heller.
        "terminal.integrated.profiles.linux": { "Ingen terminal": { "path": "/usr/sbin/nologin" } },
        "terminal.integrated.defaultProfile.linux": "Ingen terminal",
        "terminal.integrated.automationProfile.linux": { "path": "/usr/sbin/nologin" },
        "zoo-code.customStoragePath": m.lager,
        "zoo-code.autoImportSettingsPath": m.hjem.join("zoo-settings.json"),
    })
}

/// Tastene som åpner terminalen eller kommandolinjen, er tatt bort.
fn hurtigtaster() -> Value {
    let bort = [
        ("ctrl+`", "workbench.action.terminal.toggleTerminal"),
        ("ctrl+shift+`", "workbench.action.terminal.new"),
        ("ctrl+shift+c", "workbench.action.terminal.openNativeConsole"),
        ("ctrl+j", "workbench.action.togglePanel"),
        ("f1", "workbench.action.showCommands"),
        ("ctrl+shift+p", "workbench.action.showCommands"),
        ("ctrl+p", "workbench.action.quickOpen"),
        ("ctrl+e", "workbench.action.quickOpen"),
        ("ctrl+,", "workbench.action.openSettings"),
    ];
    Value::Array(bort.iter().map(|(tast, k)| json!({ "key": tast, "command": format!("-{k}") })).collect())
}

fn oppsett(app: &App, okt: &Okt) -> anyhow::Result<Oppsett> {
    let m = &okt.mapper;
    let pen = |v: &Value| serde_json::to_string_pretty(v);
    let mut tjenere = Map::new();
    for navn in verktoy::TJENERE {
        tjenere.insert(
            navn.to_string(),
            json!({
                "type": "streamable-http",
                "url": format!("http://127.0.0.1:{}/mcp/{}/{navn}", app.o.port, okt.merke),
                "alwaysAllow": verktoy::navn(navn),
                "timeout": 300,
                "disabled": false,
            }),
        );
    }
    let bruker = m.hjem.join("data/User");
    let filer = BTreeMap::from([
        (m.hjem.join("zoo-settings.json"), pen(&zoo_innstillinger(app, &okt.merke))?),
        (bruker.join("settings.json"), pen(&bruker_innstillinger(m))?),
        (bruker.join("keybindings.json"), pen(&hurtigtaster())?),
        (m.lager.join("settings/custom_modes.yaml"), pen(&json!({ "customModes": moduser(&app.fasit) }))?),
        (m.lager.join("settings/mcp_settings.json"), pen(&json!({ "mcpServers": tjenere }))?),
    ]);
    let kilde = app.o.hugr.join("regler");
    let roo = m.hjem.join(".roo");
    let mut mapper: Vec<(PathBuf, PathBuf)> = vec![(kilde.join("felles"), roo.join("rules"))];
    for a in &app.fasit.agenter {
        mapper.push((kilde.join(&a.modus), roo.join(format!("rules-{}", a.modus))));
    }
    Ok(Oppsett { filer, mapper })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fasit() -> Fasit {
        Fasit::les(Path::new("../hugr")).unwrap()
    }

    #[test]
    fn ingen_modus_har_annet_enn_mcp() {
        let m = moduser(&fasit());
        for slug in INNEBYGDE {
            let en = m.iter().find(|x| x["slug"] == slug).unwrap();
            assert_eq!(en["groups"], json!([]));
        }
        assert!(m.iter().all(|x| x["groups"] == json!([]) || x["groups"] == json!(["mcp"])));
    }

    #[test]
    fn den_som_kontrollerer_har_en_annen_modell_og_bare_leser() {
        let f = fasit();
        let a = |m: &str| f.agenter.iter().find(|a| a.modus == m).unwrap().clone();
        assert_ne!(a("kontroll").modell.split('/').next(), a("modellering").modell.split('/').next());
        assert_eq!(a("kontroll").tjener, "cadifai-les");
        assert_eq!(a("dirigent").tjener, "cadifai-les");
    }

    #[test]
    fn bare_egne_vanlige_filer_leses() {
        let mappe = std::env::temp_dir().join(format!("okt-{}", Uuid::new_v4()));
        std::fs::create_dir(&mappe).unwrap();
        let (fil, lenke) = (mappe.join("a"), mappe.join("b"));
        std::fs::write(&fil, "hei").unwrap();
        std::os::unix::fs::symlink(&fil, &lenke).unwrap();
        let uid = std::fs::metadata(&fil).unwrap().uid();
        assert_eq!(les_eid(&fil, uid, 10).unwrap(), b"hei");
        assert!(les_eid(&fil, uid + 1, 10).is_err());
        assert!(les_eid(&fil, uid, 2).is_err());
        assert!(les_eid(&lenke, uid, 10).is_err());
        assert!(les_eid(&mappe, uid, 10_000).is_err());
        std::fs::remove_dir_all(&mappe).unwrap();
    }
}
