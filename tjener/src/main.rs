//! Tjeneren til Cadifai SolidCraft.
//!
//! Én prosess som eier alt: flaten, innloggingen gjennom Kontakter,
//! prosjektene (ett Git-repo per prosjekt), SolidCraft i nettleseren
//! (WASM-pakken, servert herfra) og på tjeneren (`solidcraft-cli`),
//! kontrollen av STEP-filer med OpenCascade, og den assisterende hugren.
//!
//! Samtalen med hugren går i Zoo Code, i en code-server per kontakt
//! (`okt.rs`, startet av `forelder.rs`). Forslag på en gren lages av
//! løkka fra etappe 1 (`hugr.rs`, `mcp.rs`). Begge resonnerer gjennom
//! Opper og når bare verktøyene MCP-tjenerne her gir dem: aldri SolidCraft direkte, filer, terminal eller Git.
//! Containeren har verken `docker.sock`, `~/dev` eller nøkler til GitHub.

mod api;
mod bro;
mod cad;
mod db;
mod diff;
mod forelder;
mod git;
mod hugr;
mod innlogging;
mod mcp;
mod okt;
mod proxy;
mod samtaler;
mod verktoy;

use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use axum::{
    extract::{ConnectInfo, DefaultBodyLimit, Request, State},
    http::{header, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{any, get, post},
    Router,
};
use tower_http::services::{ServeDir, ServeFile};

pub struct Oppsett {
    pub port: u16,
    /// Dataene utenfor Git-repoet til drengen: prosjektrepoene,
    /// arbeidstrærne til hugren, bildene og eksportene.
    pub data: PathBuf,
    pub flate: PathBuf,
    /// Den utpakkede `solidcraft-web`, med `.br` ved siden av de store filene.
    pub sc_web: PathBuf,
    pub sc_cli: PathBuf,
    /// Utgaven av SolidCraft som er pinnet, den samme for web og CLI.
    pub sc_versjon: String,
    /// Programmet som kontrollerer en STEP-fil med OpenCascade.
    pub occt: PathBuf,
    pub opper_base: String,
    /// Nøkkelen til Opper, lest som root før tjeneren byttet bruker.
    /// `None` når Bitvordr ikke har levert `shared/opper`.
    pub opper_nokkel: Option<String>,
    pub modell: String,
    /// Tak for én jobb hos hugren, og for firmaet per kalendermåned.
    pub maks_tokens_jobb: i64,
    pub maks_tokens_maaned: i64,
    pub maks_runder: usize,
    pub maks_sekunder: u64,
    /// Adressene til rutr-gateway på nettet til drengen. Bare kall derfra
    /// når flaten og API-et. Tom (prøven): alle.
    pub rutr: Vec<IpAddr>,
    /// Fasiten for agentene, reglene deres og kommandokatalogen.
    pub hugr: PathBuf,
    /// Det bygget fant om utgaven av Zoo Code.
    pub zoo_fil: PathBuf,
}

pub struct App {
    pub o: Oppsett,
    pub http: reqwest::Client,
    pub inn: Arc<innlogging::Innlogging>,
    pub db: sqlx::PgPool,
    pub cad: cad::Cad,
    /// Jobbene hugren arbeider med nå, etter nøkkelen MCP-tjeneren
    /// kjenner dem på.
    pub kjoringer: std::sync::Mutex<HashMap<String, Arc<mcp::Kjoring>>>,
    /// Hvor mange jobber hugren har samtidig.
    pub hugr_ko: tokio::sync::Semaphore,
    /// Til svar som strømmer fra Opper: ingen frist på hele svaret.
    pub strom_http: reqwest::Client,
    pub fasit: okt::Fasit,
    pub katalog: verktoy::Katalog,
    pub okter: okt::Okter,
}

pub fn miljo(navn: &str, standard: &str) -> String {
    std::env::var(navn).ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| standard.to_string())
}

fn les_hemmelighet(fil: &str) -> Option<String> {
    std::fs::read_to_string(fil).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

/// Går fra root til brukeren tjeneren skal kjøre som. Hemmelighetene er
/// lest før dette, og filene deres kan bare root åpne. Da når verken
/// `solidcraft-cli` eller noe annet tjeneren starter, nøklene.
fn bli_vanlig_bruker() {
    // SAFETY: kalles før det finnes andre tråder.
    unsafe {
        if libc::geteuid() != 0 {
            return;
        }
        let uid: libc::uid_t = miljo("KJOR_SOM_UID", "10001").parse().unwrap_or(10001);
        let gid: libc::gid_t = miljo("KJOR_SOM_GID", "10001").parse().unwrap_or(10001);
        if libc::setgroups(0, std::ptr::null()) != 0 || libc::setgid(gid) != 0 || libc::setuid(uid) != 0 {
            eprintln!("Kunne ikke gi fra seg root. Avslutter.");
            std::process::exit(1);
        }
    }
}

fn main() -> anyhow::Result<()> {
    let mut arg = std::env::args().skip(1);
    if arg.next().as_deref() == Some("okt") {
        forelder::okt(arg);
    }
    // Forelderen beholder root og starter øktene. Herfra er dette tjeneren.
    let linje = forelder::del_i_to();
    // Hemmelighetene leses som root, og så gir tjeneren fra seg root.
    let opper_nokkel = std::env::var("OPPER_NOKKEL").ok().filter(|v| !v.is_empty()).or_else(|| les_hemmelighet(&miljo("OPPER_FIL", "/hemmelig/opper/TOKEN-VALUE")));
    let db_passord = les_hemmelighet(&miljo("DATABASE_PASSORD_FIL", "/hemmelig/postgres/PASS"));
    bli_vanlig_bruker();

    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(start(opper_nokkel, db_passord, linje))
}

async fn start(opper_nokkel: Option<String>, db_passord: Option<String>, linje: Option<std::os::unix::net::UnixStream>) -> anyhow::Result<()> {
    let o = Oppsett {
        port: miljo("PORT", "8520").parse()?,
        data: PathBuf::from(miljo("DATA", "/data")),
        flate: PathBuf::from(miljo("FLATE", "/opt/cadifai/flate")),
        sc_web: PathBuf::from(miljo("SOLIDCRAFT_WEB", "/opt/solidcraft/web")),
        sc_cli: PathBuf::from(miljo("SOLIDCRAFT_CLI", "/opt/solidcraft/solidcraft-cli")),
        sc_versjon: miljo("SOLIDCRAFT_VERSJON", "0.76.0"),
        occt: PathBuf::from(miljo("OCCT_KONTROLL", "/usr/local/bin/occt-kontroll")),
        opper_base: miljo("OPPER_BASE", "https://api.opper.ai/v3/compat").trim_end_matches('/').to_string(),
        opper_nokkel,
        modell: miljo("HUGR_MODELL", "anthropic/claude-sonnet-5-5"),
        maks_tokens_jobb: miljo("HUGR_MAKS_TOKENS_JOBB", "200000").parse()?,
        maks_tokens_maaned: miljo("HUGR_MAKS_TOKENS_MAANED", "5000000").parse()?,
        maks_runder: miljo("HUGR_MAKS_RUNDER", "14").parse()?,
        maks_sekunder: miljo("HUGR_MAKS_SEKUNDER", "360").parse()?,
        rutr: miljo("RUTR", "").split(',').filter_map(|a| a.trim().parse().ok()).collect(),
        hugr: PathBuf::from(miljo("HUGR", "/opt/cadifai/hugr")),
        zoo_fil: PathBuf::from(miljo("ZOO_FIL", "/opt/cadifai/zoo.json")),
    };
    for mappe in ["prosjekter", "arbeid", "bilder", "eksport", "tmp"] {
        std::fs::create_dir_all(o.data.join(mappe))?;
    }
    // Øktene til kontaktene går i samme container. Designene er bare for
    // tjeneren, uansett hvilke rettigheter mappen fikk på verten.
    std::fs::set_permissions(&o.data, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    if o.opper_nokkel.is_none() {
        eprintln!("Nøkkelen til Opper mangler. Editoren og revisjonene virker, men hugren svarer ikke før Bitvordr har levert shared/opper og drengen er startet på nytt.");
    }

    let db = db::koble(db_passord).await?;
    db::migrer(&db).await?;
    // Jobber som sto og gikk da tjeneren stoppet, kommer ikke videre.
    db::rydd_avbrutte(&db).await?;

    let http = reqwest::Client::builder().user_agent("cadifai-solidcraft").timeout(Duration::from_secs(180)).build()?;
    let strom_http = reqwest::Client::builder().user_agent("cadifai-solidcraft").connect_timeout(Duration::from_secs(15)).read_timeout(Duration::from_secs(300)).build()?;
    let fasit = okt::Fasit::les(&o.hugr)?;
    let katalog = verktoy::Katalog::les(&o.hugr.join("kommandoer.json"))?;
    let okter = okt::Okter::ny(linje, miljo("MAKS_OKTER", "12").parse()?)?;
    let cad = cad::Cad::ny(&o);
    let app = Arc::new(App {
        o,
        http,
        inn: innlogging::Innlogging::fra_miljo(),
        db,
        cad,
        kjoringer: std::sync::Mutex::new(HashMap::new()),
        hugr_ko: tokio::sync::Semaphore::new(2),
        strom_http,
        fasit,
        katalog,
        okter,
    });
    let vakt = app.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            for okt in vakt.okter.alle() {
                if let Err(e) = samtaler::registrer(&vakt, &okt).await {
                    eprintln!("Samtaler: {e:#}");
                }
            }
            vakt.okter.rydd().await;
        }
    });
    git::rydd_arbeid(&app).await;

    // WASM-pakken: `.br` ved siden av fila sendes når nettleseren tar
    // Brotli. Filer med hash i navnet endres aldri.
    let sc = ServeDir::new(&app.o.sc_web).precompressed_br().append_index_html_on_directories(true);
    let flate = ServeDir::new(&app.o.flate).precompressed_br();

    let ruter = Router::new()
        .route("/healthz", get(|| async { "ok\n" }))
        .route("/oidc/logg-inn", get(innlogging::logg_inn))
        .route("/oidc/tilbake", get(innlogging::tilbake))
        .route("/oidc/fornyet", get(innlogging::fornyet))
        .route("/oidc/ferdig", get(innlogging::ferdig))
        .route("/oidc/logg-ut", get(innlogging::logg_ut))
        .route("/api/meg", get(api::meg))
        .route("/api/firma", post(api::velg_firma))
        .route("/api/prosjekter", get(api::prosjekter).post(api::nytt_prosjekt))
        .route("/api/prosjekter/{id}", get(api::prosjekt).patch(api::endre_prosjekt).delete(api::slett_prosjekt))
        .route("/api/prosjekter/{id}/revisjoner", get(api::revisjoner))
        .route("/api/prosjekter/{id}/revisjoner/{rev}/design", get(api::design))
        .route("/api/prosjekter/{id}/revisjoner/{rev}/step", post(api::eksporter_step))
        // Et design kan være stort. SolidCraft tar selv ikke imot mer enn 16 MiB.
        .route("/api/prosjekter/{id}/lagre", post(api::lagre).layer(DefaultBodyLimit::max(api::MAKS_DESIGN + 64 * 1024)))
        .route("/api/prosjekter/{id}/tilbakestill", post(api::tilbakestill))
        .route("/api/prosjekter/{id}/diff", get(api::diff))
        .route("/api/prosjekter/{id}/bilde/{rev}", get(api::bilde))
        .route("/api/prosjekter/{id}/eksporter", get(api::eksporter))
        .route("/api/prosjekter/{id}/eksporter/{eid}/fil", get(api::eksport_fil))
        .route("/api/prosjekter/{id}/forslag", get(api::forslagsliste).post(api::nytt_forslag))
        .route("/api/prosjekter/{id}/forslag/{fid}", get(api::forslag))
        .route("/api/prosjekter/{id}/forslag/{fid}/godta", post(api::godta))
        .route("/api/prosjekter/{id}/forslag/{fid}/forkast", post(api::forkast))
        .route("/api/prosjekter/{id}/forslag/{fid}/stopp", post(api::stopp))
        .route("/api/forbruk", get(api::forbruk))
        .route("/api/samtale/start", post(api::start_samtale))
        .route("/api/samtale/ny", post(samtaler::ny))
        .route("/api/prosjekter/{id}/samtaler", get(samtaler::liste))
        .route("/api/prosjekter/{id}/samtaler/{sid}", axum::routing::delete(samtaler::slett))
        .route("/api/prosjekter/{id}/samtaler/{sid}/aapne", post(samtaler::aapne))
        .route("/api/prosjekter/{id}/innsyn/{kontakt}/{sid}", get(samtaler::en))
        .route("/api/bro/neste", get(bro::neste))
        // Svaret på document.export er hele designet, pakket i JSON.
        .route("/api/bro/svar", post(bro::svar).layer(DefaultBodyLimit::max(2 * api::MAKS_DESIGN)))
        .route("/ide", any(proxy::ide))
        .route("/ide/", any(proxy::ide))
        .route("/ide/{*sti}", any(proxy::ide))
        .route("/intern/opper/{merke}/{*sti}", any(proxy::opper))
        .route("/mcp/{merke}/{tjener}", post(verktoy::mcp).get(mcp::ikke_stotte).delete(mcp::ikke_stotte))
        .route("/mcp", post(mcp::kall).get(mcp::ikke_stotte).delete(mcp::ikke_stotte))
        .nest_service(&format!("/sc/{}", app.o.sc_versjon), sc)
        .nest_service("/flate", flate)
        .route_service("/", ServeFile::new(app.o.flate.join("index.html")))
        .layer(middleware::from_fn_with_state(app.clone(), adgang))
        .with_state(app.clone());

    let adresse = SocketAddr::from(([0, 0, 0, 0], app.o.port));
    let lytter = tokio::net::TcpListener::bind(adresse).await?;
    eprintln!("Cadifai SolidCraft lytter på {adresse} (SolidCraft {}, modell {})", app.o.sc_versjon, app.o.modell);
    axum::serve(lytter, ruter.into_make_service_with_connect_info::<SocketAddr>()).await?;
    Ok(())
}

/// Sant når kallet endrer noe og kommer fra en annen side enn tjenesten
/// selv. Nettleseren setter `Origin`, og en side kan ikke endre den.
fn fremmed(app: &App, metode: &Method, h: &axum::http::HeaderMap) -> bool {
    if metode == Method::GET || metode == Method::HEAD || metode == Method::OPTIONS {
        return false;
    }
    match h.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        Some(origin) => !origin.eq_ignore_ascii_case(app.inn.opphav()),
        None => h.get("sec-fetch-site").is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"cross-site")),
    }
}

/// Overskriftene på det som serveres som filer.
fn filoverskrifter(sti: &str, svar: &mut Response) {
    let h = svar.headers_mut();
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    // Pakken til SolidCraft ligger under utgaven den er pinnet til, og
    // Vite setter hash i navnene. De filene endres aldri.
    let fast = (sti.starts_with("/sc/") && !sti.ends_with('/') && !sti.ends_with(".html")) || sti.starts_with("/flate/assets/");
    let verdi = if fast { "public, max-age=31536000, immutable" } else { "no-cache" };
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(verdi));
}

/// Hvem som slipper inn.
///
/// - `/healthz` er åpen.
/// - `/mcp` og `/intern/` er bare for hugren. Kallet må komme fra maskinen
///   selv og ha nøkkelen til en jobb som går nå (`mcp.rs`), eller merket
///   til en økt (`okt.rs`). Ingenting annet slipper inn derfra.
/// - Resten må komme fra rutr-gateway (`cadifai-solidcraft.kode15.app`)
///   og krever en økt fra Kontakter med `cadifai-solidcraft:bruk`.
///   `/oidc/` og de små filene til flaten er åpne, så innloggingen kan
///   begynne. WASM-pakken under `/sc/` krever økt.
/// - Kall som endrer noe, slipper ikke inn fra andre sider.
async fn adgang(State(app): State<Arc<App>>, ConnectInfo(fra): ConnectInfo<SocketAddr>, mut foresporsel: Request, neste: Next) -> Response {
    let sti = foresporsel.uri().path().to_string();
    if sti == "/healthz" {
        return neste.run(foresporsel).await;
    }
    if sti == "/mcp" || sti.starts_with("/mcp/") || sti.starts_with("/intern/") {
        if fra.ip().is_loopback() {
            return neste.run(foresporsel).await;
        }
        return (StatusCode::FORBIDDEN, "Bare for hugren i drengen.\n").into_response();
    }
    if fra.ip().is_loopback() && !app.o.rutr.is_empty() {
        return (StatusCode::FORBIDDEN, "Prosessene i drengen når bare /mcp.\n").into_response();
    }
    if !app.o.rutr.is_empty() && !app.o.rutr.contains(&fra.ip()) {
        return (StatusCode::FORBIDDEN, "Cadifai 3D-CAD nås på cadifai-solidcraft.kode15.app.\n").into_response();
    }
    if fremmed(&app, foresporsel.method(), foresporsel.headers()) {
        return (StatusCode::FORBIDDEN, "Cadifai 3D-CAD tar ikke imot kall fra andre sider.\n").into_response();
    }
    let fil = sti == "/" || sti.starts_with("/flate/") || sti.starts_with("/sc/");
    if sti.starts_with("/oidc/") || sti.starts_with("/flate/") {
        let mut svar = neste.run(foresporsel).await;
        if fil {
            filoverskrifter(&sti, &mut svar);
        }
        return svar;
    }
    let h = foresporsel.headers();
    let sti_og_sporring = foresporsel.uri().path_and_query().map(|p| p.as_str().to_string()).unwrap_or(sti.clone());
    let (person, igjen) = match app.inn.person(h).await {
        None => return innlogging::uten_okt(&app, h, &sti_og_sporring),
        Some((p, _)) if !p.kan_bruke => return innlogging::uten_tilgang(h, &p),
        Some(x) => x,
    };
    foresporsel.extensions_mut().insert(person);
    foresporsel.extensions_mut().insert(api::OktIgjen(igjen));
    let mut svar = neste.run(foresporsel).await;
    if fil {
        filoverskrifter(&sti, &mut svar);
    } else if !svar.headers().contains_key(header::CACHE_CONTROL) {
        svar.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    svar
}
