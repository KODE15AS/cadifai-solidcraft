//! API-et flaten bruker. Alt gjelder firmaet personen arbeider for:
//! hvert oppslag spør med firma-id fra økten, aldri fra forespørselen.

use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, atomic::Ordering, Arc, Mutex},
};

use axum::{
    extract::{Extension, Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{cad, db, diff, git, hugr, innlogging::Person, mcp, App};

/// SolidCraft tar selv ikke imot mer enn 16 MiB i `document.import`.
pub const MAKS_DESIGN: usize = 16 * 1024 * 1024;
const MAKS_PROSJEKTER: usize = 500;

/// Sekundene økten har igjen, satt av `adgang`.
#[derive(Clone, Copy)]
pub struct OktIgjen(pub u64);

pub struct Feil(StatusCode, Value);

impl Feil {
    pub fn ny(status: StatusCode, tekst: impl Into<String>) -> Feil {
        Feil(status, json!({ "feil": tekst.into() }))
    }
    fn ugyldig(tekst: impl Into<String>) -> Feil {
        Feil::ny(StatusCode::BAD_REQUEST, tekst)
    }
    fn finnes_ikke(hva: &str) -> Feil {
        Feil::ny(StatusCode::NOT_FOUND, format!("{hva} finnes ikke."))
    }
    fn konflikt(tekst: impl Into<String>) -> Feil {
        Feil::ny(StatusCode::CONFLICT, tekst)
    }
}

impl IntoResponse for Feil {
    fn into_response(self) -> Response {
        (self.0, Json(self.1)).into_response()
    }
}

impl From<anyhow::Error> for Feil {
    fn from(e: anyhow::Error) -> Feil {
        eprintln!("API: {e:#}");
        Feil::ny(StatusCode::INTERNAL_SERVER_ERROR, format!("Noe gikk galt: {e}"))
    }
}

impl From<sqlx::Error> for Feil {
    fn from(e: sqlx::Error) -> Feil {
        eprintln!("API: databasen: {e}");
        Feil::ny(StatusCode::INTERNAL_SERVER_ERROR, "Databasen svarte ikke.")
    }
}

impl From<std::io::Error> for Feil {
    fn from(e: std::io::Error) -> Feil {
        eprintln!("API: fil: {e}");
        Feil::ny(StatusCode::INTERNAL_SERVER_ERROR, "En fil kunne ikke leses eller skrives.")
    }
}

pub type Svar<T = Json<Value>> = Result<T, Feil>;

/// Firmaet personen arbeider for. Uten firma i Kontakter er det ingen kunde.
pub fn firma(p: &Person) -> Result<i64, Feil> {
    p.firma.as_ref().map(|f| f.id).ok_or_else(|| Feil::ny(StatusCode::FORBIDDEN, "Du er ikke knyttet til noe firma i Kontakter. Prosjektene tilhører et firma."))
}

async fn hent_prosjekt(app: &App, p: &Person, id: Uuid) -> Result<(db::Prosjekt, PathBuf), Feil> {
    let f = firma(p)?;
    let prosjekt = db::prosjekt(&app.db, f, id).await?.ok_or_else(|| Feil::finnes_ikke("Prosjektet"))?;
    let repo = git::repo(app, f, id);
    Ok((prosjekt, repo))
}

async fn krev_revisjon(repo: &std::path::Path, rev: &str) -> Result<(), Feil> {
    if git::finnes(repo, rev).await {
        Ok(())
    } else {
        Err(Feil::finnes_ikke("Revisjonen"))
    }
}

fn navn_ok(navn: &str) -> Result<String, Feil> {
    let n: String = navn.split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() || n.chars().count() > 120 {
        return Err(Feil::ugyldig("Navnet må ha mellom 1 og 120 tegn."));
    }
    Ok(n)
}

/// `GET /api/meg`
pub async fn meg(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Extension(igjen): Extension<OktIgjen>) -> Svar {
    let brukt = match &p.firma {
        Some(f) => db::tokens_denne_maaneden(&app.db, f.id).await.unwrap_or(0),
        None => 0,
    };
    Ok(Json(json!({
        "person": { "id": p.id, "navn": p.visningsnavn() },
        "firma": p.firma,
        "firmaer": p.firmaer,
        "okt_sekunder": igjen.0,
        "solidcraft": { "versjon": app.o.sc_versjon, "sti": format!("/sc/{}/", app.o.sc_versjon) },
        "hugr": { "klar": app.o.opper_nokkel.is_some(), "modell": app.o.modell, "modeller": app.fasit.modeller.keys().collect::<Vec<_>>(), "tokens_brukt": brukt, "tokens_tak": app.o.maks_tokens_maaned },
    })))
}

#[derive(Deserialize)]
pub struct VelgFirma {
    id: i64,
}

/// `POST /api/firma`
pub async fn velg_firma(State(app): State<Arc<App>>, h: HeaderMap, Json(inn): Json<VelgFirma>) -> Svar {
    if !app.inn.velg_firma(&h, inn.id) {
        return Err(Feil::ny(StatusCode::FORBIDDEN, "Du er ikke knyttet til dette firmaet."));
    }
    Ok(Json(json!({ "ok": true })))
}

/// `GET /api/prosjekter`
pub async fn prosjekter(State(app): State<Arc<App>>, Extension(p): Extension<Person>) -> Svar {
    let f = firma(&p)?;
    let mut ut = Vec::new();
    for pr in db::prosjekter(&app.db, f).await? {
        let hode = git::hode(&git::repo(&app, f, pr.id), "main").await.unwrap_or(None);
        let mut v = serde_json::to_value(&pr).unwrap_or_default();
        v["hode"] = json!(hode);
        ut.push(v);
    }
    Ok(Json(json!({ "prosjekter": ut })))
}

#[derive(Deserialize)]
pub struct Navn {
    navn: String,
}

/// `POST /api/prosjekter`: nytt prosjekt, med sitt eget Git-repo.
pub async fn nytt_prosjekt(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Json(inn): Json<Navn>) -> Svar {
    let f = firma(&p)?;
    let navn = navn_ok(&inn.navn)?;
    if db::prosjekter(&app.db, f).await?.len() >= MAKS_PROSJEKTER {
        return Err(Feil::konflikt(format!("Firmaet har {MAKS_PROSJEKTER} prosjekter, som er taket.")));
    }
    let id = Uuid::new_v4();
    git::opprett(&git::repo(&app, f, id)).await?;
    let pr = db::nytt_prosjekt(&app.db, id, f, &navn, &p.id, &p.visningsnavn()).await?;
    eprintln!("Prosjekt: {} ({}) opprettet «{navn}» ({id}) for firma {f}.", p.navn, p.id);
    Ok(Json(json!({ "prosjekt": pr, "hode": null })))
}

/// `GET /api/prosjekter/{id}`
pub async fn prosjekt(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path(id): Path<Uuid>) -> Svar {
    let (pr, repo) = hent_prosjekt(&app, &p, id).await?;
    Ok(Json(json!({ "prosjekt": pr, "hode": git::hode(&repo, "main").await? })))
}

/// `PATCH /api/prosjekter/{id}`
pub async fn endre_prosjekt(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path(id): Path<Uuid>, Json(inn): Json<Navn>) -> Svar {
    let f = firma(&p)?;
    let pr = db::endre_prosjekt(&app.db, f, id, &navn_ok(&inn.navn)?).await?.ok_or_else(|| Feil::finnes_ikke("Prosjektet"))?;
    Ok(Json(json!({ "prosjekt": pr })))
}

/// `DELETE /api/prosjekter/{id}`: prosjektet tas ut av lista. Repoet blir
/// liggende, så ingenting går tapt.
pub async fn slett_prosjekt(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path(id): Path<Uuid>) -> Svar {
    let f = firma(&p)?;
    if db::forslag_i_arbeid(&app.db, id).await? {
        return Err(Feil::konflikt("Hugren arbeider i prosjektet. Vent til jobben er ferdig, eller stopp den."));
    }
    if !db::slett_prosjekt(&app.db, f, id).await? {
        return Err(Feil::finnes_ikke("Prosjektet"));
    }
    eprintln!("Prosjekt: {} ({}) slettet {id} for firma {f}.", p.navn, p.id);
    Ok(Json(json!({ "ok": true })))
}

/// `GET /api/prosjekter/{id}/revisjoner`
pub async fn revisjoner(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path(id): Path<Uuid>) -> Svar {
    let (_, repo) = hent_prosjekt(&app, &p, id).await?;
    let hode = git::hode(&repo, "main").await?;
    let liste = match &hode {
        Some(h) => git::logg(&repo, h, None, true).await?,
        None => Vec::new(),
    };
    Ok(Json(json!({ "hode": hode, "revisjoner": liste })))
}

/// `GET /api/prosjekter/{id}/revisjoner/{rev}/design`: designet slik det
/// var, som teksten SolidCraft tar imot i `document.import`.
pub async fn design(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path((id, rev)): Path<(Uuid, String)>) -> Svar<Response> {
    let (_, repo) = hent_prosjekt(&app, &p, id).await?;
    krev_revisjon(&repo, &rev).await?;
    let tekst = git::les(&repo, &rev).await?;
    Ok(([(header::CONTENT_TYPE, "application/json; charset=utf-8"), (header::CACHE_CONTROL, "private, max-age=31536000, immutable")], tekst).into_response())
}

#[derive(Deserialize)]
pub struct Lagre {
    tekst: String,
    #[serde(default)]
    melding: String,
    /// Revisjonen designet i editoren bygger på. `null` for den første.
    forelder: Option<String>,
    /// Lagre selv om `main` har fått nye revisjoner i mellomtiden.
    #[serde(default)]
    tving: bool,
}

fn melding_ok(m: &str, standard: &str) -> String {
    let m: String = m.trim().chars().filter(|c| !c.is_control() || *c == '\n').take(500).collect();
    if m.trim().is_empty() {
        standard.to_string()
    } else {
        m.trim().to_string()
    }
}

/// `POST /api/prosjekter/{id}/lagre`: hver lagring er en commit, med
/// personen som forfatter.
pub async fn lagre(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path(id): Path<Uuid>, Json(inn): Json<Lagre>) -> Svar {
    let (_, repo) = hent_prosjekt(&app, &p, id).await?;
    if inn.tekst.len() > MAKS_DESIGN {
        return Err(Feil::ny(StatusCode::PAYLOAD_TOO_LARGE, "Designet er større enn 16 MiB."));
    }
    let lest: Value = serde_json::from_str(&inn.tekst).map_err(|_| Feil::ugyldig("Designet er ikke gyldig JSON."))?;
    if !lest["format"].as_str().is_some_and(|f| f.starts_with("solidcraft/")) {
        return Err(Feil::ugyldig("Dette er ikke et design fra SolidCraft."));
    }
    let hode = git::hode(&repo, "main").await?;
    if hode != inn.forelder && !inn.tving {
        return Err(Feil(StatusCode::CONFLICT, json!({ "feil": "Prosjektet har fått en nyere revisjon enn den du arbeider på.", "flyttet": true, "hode": hode })));
    }
    if let Some(h) = &hode {
        if git::les(&repo, h).await.is_ok_and(|gammel| gammel == inn.tekst.as_bytes()) {
            return Ok(Json(json!({ "revisjon": h, "uendret": true })));
        }
    }
    let melding = melding_ok(&inn.melding, if hode.is_none() { "Første revisjon" } else { "Lagret" });
    let forfatter = git::Forfatter::person(&p.visningsnavn(), &p.id);
    match git::commit(&repo, "main", hode.as_deref(), inn.tekst.as_bytes(), &forfatter, &melding).await? {
        Ok(ny) => {
            db::rort(&app.db, id).await;
            Ok(Json(json!({ "revisjon": ny, "uendret": false })))
        }
        Err(git::Flyttet) => Err(Feil(StatusCode::CONFLICT, json!({ "feil": "Noen lagret samtidig. Prøv igjen.", "flyttet": true, "hode": git::hode(&repo, "main").await? }))),
    }
}

#[derive(Deserialize)]
pub struct Tilbakestill {
    revisjon: String,
}

/// `POST /api/prosjekter/{id}/tilbakestill`: en ny commit med innholdet
/// fra en eldre revisjon. Historikken skrives aldri om.
pub async fn tilbakestill(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path(id): Path<Uuid>, Json(inn): Json<Tilbakestill>) -> Svar {
    let (_, repo) = hent_prosjekt(&app, &p, id).await?;
    krev_revisjon(&repo, &inn.revisjon).await?;
    let hode = git::hode(&repo, "main").await?.ok_or_else(|| Feil::konflikt("Prosjektet har ingen revisjoner."))?;
    let tre = git::tre(&repo, &inn.revisjon).await?;
    if tre == git::tre(&repo, &hode).await? {
        return Ok(Json(json!({ "revisjon": hode, "uendret": true })));
    }
    let gammel = git::logg(&repo, &inn.revisjon, None, true).await?.into_iter().next();
    let melding = format!("Tilbakestilt til {}{}", &inn.revisjon[..8], gammel.map(|g| format!(": {}", g.melding)).unwrap_or_default());
    let forfatter = git::Forfatter::person(&p.visningsnavn(), &p.id);
    match git::commit_tre(&repo, "main", Some(&hode), &[&hode], &tre, &forfatter, &melding).await? {
        Ok(ny) => {
            db::rort(&app.db, id).await;
            Ok(Json(json!({ "revisjon": ny, "uendret": false })))
        }
        Err(git::Flyttet) => Err(Feil::konflikt("Noen lagret samtidig. Prøv igjen.")),
    }
}

#[derive(Deserialize)]
pub struct DiffSporring {
    fra: String,
    til: String,
}

fn nokkeltall(maal: &Value) -> Value {
    json!({
        "legemer": maal["body_count"],
        "volum_mm3": maal["total"]["volume_mm3"],
        "areal_mm2": maal["total"]["area_mm2"],
        "masse_g": maal["total"]["mass_g"],
        "grenser": cad::grenser(maal).map(|(mi, ma)| json!({ "min": mi, "maks": ma, "storrelse": [ma[0] - mi[0], ma[1] - mi[1], ma[2] - mi[2]] })),
        "liste": mcp::legemer(maal),
        "feil": maal["timeline"].as_array().map(|t| t.iter().filter(|s| !s["error"].is_null()).map(|s| json!({ "steg": s["name"], "feil": s["error"] })).collect::<Vec<_>>()),
    })
}

/// `GET /api/prosjekter/{id}/diff?fra=&til=`: endringene i ord, linjediffen
/// fra Git og målene til de to revisjonene.
pub async fn diff(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path(id): Path<Uuid>, Query(q): Query<DiffSporring>) -> Svar {
    let (_, repo) = hent_prosjekt(&app, &p, id).await?;
    krev_revisjon(&repo, &q.fra).await?;
    krev_revisjon(&repo, &q.til).await?;
    let (a, b) = tokio::try_join!(git::les(&repo, &q.fra), git::les(&repo, &q.til))?;
    let les = |t: &[u8]| serde_json::from_slice::<Value>(t).unwrap_or(Value::Null);
    let endringer = diff::endringer(&les(&a), &les(&b));
    let tekstdiff = git::diff(&repo, &q.fra, &q.til).await?;
    let (ma, mb) = tokio::join!(app.cad.maal(&a), app.cad.maal(&b));
    let tall = |m: anyhow::Result<Value>| match m {
        Ok(v) => nokkeltall(&v),
        Err(e) => json!({ "feil_maaling": e.to_string() }),
    };
    Ok(Json(json!({ "fra": q.fra, "til": q.til, "endringer": endringer, "tekstdiff": tekstdiff, "maal": { "fra": tall(ma), "til": tall(mb) } })))
}

#[derive(Deserialize)]
pub struct BildeSporring {
    /// Revisjonen bildet skal sammenlignes med: de to tegnes fra samme kamera.
    mot: Option<String>,
    visning: Option<String>,
    b: Option<u32>,
}

/// `GET /api/prosjekter/{id}/bilde/{rev}`: et bilde av revisjonen,
/// tegnet av `solidcraft-cli`. Bildene gjemmes: en revisjon endres aldri.
pub async fn bilde(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path((id, rev)): Path<(Uuid, String)>, Query(q): Query<BildeSporring>) -> Svar<Response> {
    let (_, repo) = hent_prosjekt(&app, &p, id).await?;
    krev_revisjon(&repo, &rev).await?;
    let bredde = match q.b.unwrap_or(640) {
        0..=400 => 320,
        401..=800 => 640,
        _ => 1024,
    };
    let hoyde = bredde * 3 / 4;
    let designet = git::les(&repo, &rev).await?;
    let kamera = match &q.mot {
        Some(mot) => {
            krev_revisjon(&repo, mot).await?;
            let andre = git::les(&repo, mot).await?;
            let (ma, mb) = tokio::try_join!(app.cad.maal(&designet), app.cad.maal(&andre))?;
            cad::felles_kamera(&ma, &mb)
        }
        None => cad::Kamera::Visning(q.visning.clone().filter(|v| cad::VISNINGER.contains(&v.as_str())).unwrap_or_else(|| "iso".into())),
    };
    let mappe = app.o.data.join("bilder").join(id.to_string());
    let fil = mappe.join(format!("{rev}-{}-{bredde}.png", kamera.nokkel()));
    let png = match tokio::fs::read(&fil).await {
        Ok(png) => png,
        Err(_) => {
            let png = app.cad.bilde(&designet, &kamera, bredde, hoyde).await?;
            tokio::fs::create_dir_all(&mappe).await?;
            let midlertidig = mappe.join(format!(".{}.tmp", Uuid::new_v4()));
            tokio::fs::write(&midlertidig, &png).await?;
            tokio::fs::rename(&midlertidig, &fil).await?;
            png
        }
    };
    Ok(([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "private, max-age=31536000, immutable")], png).into_response())
}

/// Eksporterer en revisjon som STEP og kontrollerer fila med OpenCascade.
/// Brukes av knappen i flaten og av verktøyet til hugren.
#[allow(clippy::too_many_arguments)]
pub async fn lag_eksport(app: &App, prosjekt: Uuid, firma: i64, navn: &str, rev: &str, design: &[u8], av: &str, av_navn: &str) -> anyhow::Result<db::Eksport> {
    let step = app.cad.step(design, navn).await?;
    let maal = app.cad.maal(design).await?;
    let occt = match app.cad.kontroller_step(&step).await {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Eksport: OpenCascade-kontrollen kunne ikke kjøres: {e:#}");
            json!({ "lest": false, "feil": "kontrollen kunne ikke kjøres på tjeneren" })
        }
    };
    let (klar, kontroll) = cad::dom(&occt, &maal);
    let id = Uuid::new_v4();
    let mappe = app.o.data.join("eksport").join(prosjekt.to_string());
    tokio::fs::create_dir_all(&mappe).await?;
    tokio::fs::write(mappe.join(format!("{id}.step")), &step).await?;
    let sha = Sha256::digest(&step).iter().map(|b| format!("{b:02x}")).collect::<String>();
    Ok(db::ny_eksport(&app.db, id, prosjekt, firma, rev, av, av_navn, &sha, step.len() as i64, klar, &kontroll).await?)
}

/// `POST /api/prosjekter/{id}/revisjoner/{rev}/step`
pub async fn eksporter_step(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path((id, rev)): Path<(Uuid, String)>) -> Svar {
    let (pr, repo) = hent_prosjekt(&app, &p, id).await?;
    krev_revisjon(&repo, &rev).await?;
    let designet = git::les(&repo, &rev).await?;
    let e = lag_eksport(&app, id, pr.firma_id, &pr.navn, &rev, &designet, &p.id, &p.visningsnavn()).await.map_err(|e| Feil::ny(StatusCode::UNPROCESSABLE_ENTITY, format!("Eksporten feilet: {e}")))?;
    Ok(Json(json!({ "eksport": e })))
}

/// `GET /api/prosjekter/{id}/eksporter`
pub async fn eksporter(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path(id): Path<Uuid>) -> Svar {
    let (pr, _) = hent_prosjekt(&app, &p, id).await?;
    Ok(Json(json!({ "eksporter": db::eksporter(&app.db, pr.firma_id, id).await? })))
}

/// `GET /api/prosjekter/{id}/eksporter/{eid}/fil`
pub async fn eksport_fil(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path((id, eid)): Path<(Uuid, Uuid)>) -> Svar<Response> {
    let (pr, _) = hent_prosjekt(&app, &p, id).await?;
    let e = db::eksport(&app.db, pr.firma_id, id, eid).await?.ok_or_else(|| Feil::finnes_ikke("Eksporten"))?;
    let fil = tokio::fs::read(app.o.data.join("eksport").join(id.to_string()).join(format!("{eid}.step"))).await.map_err(|_| Feil::finnes_ikke("Fila"))?;
    let navn = format!("{}-{}.step", cad::filnavn(&pr.navn), &e.revisjon[..8.min(e.revisjon.len())]);
    Ok(([(header::CONTENT_TYPE, "model/step".to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{navn}\"")), (header::CACHE_CONTROL, "private, no-store".to_string())], fil).into_response())
}

/// `GET /api/prosjekter/{id}/forslag`
pub async fn forslagsliste(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path(id): Path<Uuid>) -> Svar {
    let (pr, _) = hent_prosjekt(&app, &p, id).await?;
    Ok(Json(json!({ "forslag": db::forslagsliste(&app.db, pr.firma_id, id).await? })))
}

#[derive(Deserialize)]
pub struct NyttForslag {
    oppdrag: String,
}

/// `POST /api/prosjekter/{id}/forslag`: kunden gir hugren en jobb.
/// Tjeneren lager et arbeidstre på en ny gren og vekker hugren.
pub async fn nytt_forslag(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path(id): Path<Uuid>, Json(inn): Json<NyttForslag>) -> Svar {
    let (pr, repo) = hent_prosjekt(&app, &p, id).await?;
    if app.o.opper_nokkel.is_none() {
        return Err(Feil::ny(StatusCode::SERVICE_UNAVAILABLE, "Hugren er ikke koblet til Opper ennå. Nøkkelen (shared/opper) må leveres av Bitvordr."));
    }
    let oppdrag = inn.oppdrag.trim().to_string();
    if oppdrag.chars().count() < 3 || oppdrag.chars().count() > 4000 {
        return Err(Feil::ugyldig("Beskriv jobben med mellom 3 og 4000 tegn."));
    }
    let Some(basis) = git::hode(&repo, "main").await? else {
        return Err(Feil::konflikt("Lagre designet først. Hugren arbeider ut fra den siste revisjonen."));
    };
    if db::forslag_i_arbeid(&app.db, id).await? {
        return Err(Feil::konflikt("Hugren arbeider allerede med en jobb i dette prosjektet."));
    }
    if db::tokens_denne_maaneden(&app.db, pr.firma_id).await? >= app.o.maks_tokens_maaned {
        return Err(Feil::ny(StatusCode::TOO_MANY_REQUESTS, "Firmaet har brukt opp månedens ramme for hugren."));
    }
    let fid = Uuid::new_v4();
    let gren = format!("forslag/{fid}");
    let tre = git::arbeidstre(&app, fid);
    git::arbeidstre_ny(&repo, &tre, &gren, &basis).await?;
    let f = match db::nytt_forslag(&app.db, fid, id, pr.firma_id, &oppdrag, &gren, &basis, &p.id, &p.visningsnavn()).await {
        Ok(f) => f,
        Err(e) => {
            git::arbeidstre_fjern(&repo, &tre).await;
            let _ = git::gren_slett(&repo, &gren).await;
            return Err(e.into());
        }
    };
    let kjoring = Arc::new(mcp::Kjoring {
        forslag: fid,
        prosjekt: id,
        prosjektnavn: pr.navn.clone(),
        firma: pr.firma_id,
        person: p.id.clone(),
        person_navn: p.visningsnavn(),
        repo,
        tre,
        hode: Mutex::new(basis.clone()),
        stopp: AtomicBool::new(false),
    });
    hugr::start(app.clone(), kjoring, oppdrag, basis);
    Ok(Json(json!({ "forslag": f })))
}

/// `GET /api/prosjekter/{id}/forslag/{fid}`: forslaget med stegene hugren
/// har gjort, revisjonene på grenen og eksportene.
pub async fn forslag(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path((id, fid)): Path<(Uuid, Uuid)>) -> Svar {
    let (pr, repo) = hent_prosjekt(&app, &p, id).await?;
    let f = db::forslag(&app.db, pr.firma_id, id, fid).await?.ok_or_else(|| Feil::finnes_ikke("Forslaget"))?;
    let hode = f.hode.clone().unwrap_or_else(|| f.basis.clone());
    let revisjoner = if hode != f.basis && git::finnes(&repo, &hode).await { git::logg(&repo, &hode, Some(&f.basis), false).await.unwrap_or_default() } else { Vec::new() };
    let ider: Vec<&str> = revisjoner.iter().map(|r| r.id.as_str()).collect();
    let eksporter: Vec<db::Eksport> = db::eksporter(&app.db, pr.firma_id, id).await?.into_iter().filter(|e| ider.contains(&e.revisjon.as_str())).collect();
    let main = git::hode(&repo, "main").await?;
    Ok(Json(json!({ "forslag": f, "revisjoner": revisjoner, "eksporter": eksporter, "hovedgren": main, "hovedgren_flyttet": main.as_deref() != Some(f.basis.as_str()) })))
}

/// `POST /api/prosjekter/{id}/forslag/{fid}/godta`: den kritiske
/// handlingen, og bare kundens knapp. Forslaget flettes inn i `main` som
/// en commit med to foreldre, med kunden som forfatter.
pub async fn godta(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path((id, fid)): Path<(Uuid, Uuid)>) -> Svar {
    let (pr, repo) = hent_prosjekt(&app, &p, id).await?;
    let f = db::forslag(&app.db, pr.firma_id, id, fid).await?.ok_or_else(|| Feil::finnes_ikke("Forslaget"))?;
    if f.status != "klart" {
        return Err(Feil::konflikt("Bare et forslag som er klart, kan godtas."));
    }
    let hode = f.hode.clone().filter(|h| *h != f.basis).ok_or_else(|| Feil::konflikt("Forslaget har ingen endringer."))?;
    krev_revisjon(&repo, &hode).await?;
    let main = git::hode(&repo, "main").await?.ok_or_else(|| Feil::konflikt("Prosjektet har ingen revisjoner."))?;
    let tre = if main == f.basis {
        git::tre(&repo, &hode).await?
    } else {
        git::flett_tre(&repo, &main, &hode).await?.ok_or_else(|| Feil::konflikt("Designet er endret siden forslaget ble laget, og endringene treffer de samme stedene. Forkast forslaget og be hugren om det på nytt."))?
    };
    let tittel = if f.tittel.is_empty() { f.oppdrag.lines().next().unwrap_or("").chars().take(72).collect::<String>() } else { f.tittel.clone() };
    let melding = format!("Godtatt forslag: {tittel}\n\nOppdrag: {}\nForslag: {fid}", f.oppdrag);
    let forfatter = git::Forfatter::person(&p.visningsnavn(), &p.id);
    let ny = match git::commit_tre(&repo, "main", Some(&main), &[&main, &hode], &tre, &forfatter, &melding).await? {
        Ok(ny) => ny,
        Err(git::Flyttet) => return Err(Feil::konflikt("Noen lagret samtidig. Prøv igjen.")),
    };
    db::forslag_avgjort(&app.db, fid, "godtatt", Some(&ny)).await?;
    // Commitene til forslaget nås nå fra main. Grenen trengs ikke lenger.
    let _ = git::gren_slett(&repo, &f.gren).await;
    db::rort(&app.db, id).await;
    eprintln!("Forslag: {} ({}) godtok {fid} i prosjekt {id}.", p.navn, p.id);
    Ok(Json(json!({ "revisjon": ny })))
}

/// `POST /api/prosjekter/{id}/forslag/{fid}/forkast`: grenen slettes.
pub async fn forkast(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path((id, fid)): Path<(Uuid, Uuid)>) -> Svar {
    let (pr, repo) = hent_prosjekt(&app, &p, id).await?;
    let f = db::forslag(&app.db, pr.firma_id, id, fid).await?.ok_or_else(|| Feil::finnes_ikke("Forslaget"))?;
    if !db::forslag_avgjort(&app.db, fid, "forkastet", None).await? {
        return Err(Feil::konflikt("Forslaget kan ikke forkastes nå."));
    }
    let _ = git::gren_slett(&repo, &f.gren).await;
    Ok(Json(json!({ "ok": true })))
}

/// `POST /api/prosjekter/{id}/forslag/{fid}/stopp`: ber hugren stoppe.
pub async fn stopp(State(app): State<Arc<App>>, Extension(p): Extension<Person>, Path((id, fid)): Path<(Uuid, Uuid)>) -> Svar {
    let (pr, _) = hent_prosjekt(&app, &p, id).await?;
    db::forslag(&app.db, pr.firma_id, id, fid).await?.ok_or_else(|| Feil::finnes_ikke("Forslaget"))?;
    let funnet = app.kjoringer.lock().unwrap().values().find(|k| k.forslag == fid).cloned();
    match funnet {
        Some(k) => {
            k.stopp.store(true, Ordering::Relaxed);
            Ok(Json(json!({ "ok": true })))
        }
        None => Err(Feil::konflikt("Jobben går ikke nå.")),
    }
}

/// `GET /api/forbruk`: forbruket til firmaet hos hugren.
pub async fn forbruk(State(app): State<Arc<App>>, Extension(p): Extension<Person>) -> Svar {
    let f = firma(&p)?;
    Ok(Json(json!({
        "maaneder": db::forbruk_per_maaned(&app.db, f).await?,
        "jobber": db::forbruk_per_jobb(&app.db, f).await?,
        "tokens_brukt": db::tokens_denne_maaneden(&app.db, f).await?,
        "tokens_tak": app.o.maks_tokens_maaned,
        "modell": app.o.modell,
    })))
}

/// `POST /api/samtale/start`: starter kontaktens egen code-server, eller
/// svarer at den alt går.
pub async fn start_samtale(State(app): State<Arc<App>>, Extension(p): Extension<Person>) -> Svar {
    firma(&p)?;
    if !app.okter.klar() {
        return Err(Feil::ny(StatusCode::SERVICE_UNAVAILABLE, "Samtalen med hugren er ikke tilgjengelig nå. Editoren virker som før."));
    }
    let okt = app.okter.start(&app, &p).await.map_err(|e| Feil::ny(StatusCode::SERVICE_UNAVAILABLE, e.to_string()))?;
    // Code-serveren bruker et par sekunder. Svarer den ikke innen fristen,
    // viser `/ide/` en side som laster seg selv på nytt.
    for _ in 0..75 {
        if okt.koble().await.is_ok() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    Ok(Json(json!({ "ok": true, "sti": "/ide/" })))
}
