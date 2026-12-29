//! Prosjektregisteret, forslagene, eksportene og forbruksloggen.
//!
//! Designene bor i Git, ikke her. Databasen er `cadifai_solidcraft` hos
//! drengen `postgres`, på `postgres-nett`. Hver rad har `firma_id`
//! (firmaet i Kontakter), og hvert oppslag spør med den.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{postgres::PgConnectOptions, postgres::PgPoolOptions, FromRow, PgPool};
use uuid::Uuid;

use crate::miljo;

pub async fn koble(passord: Option<String>) -> anyhow::Result<PgPool> {
    let valg = match std::env::var("DATABASE_URL").ok().filter(|v| !v.is_empty()) {
        // Prøven: hele adressen.
        Some(url) => url.parse::<PgConnectOptions>()?,
        None => {
            let Some(passord) = passord else {
                anyhow::bail!("Passordet til databasen mangler (DATABASE_PASSORD_FIL). Bitvordr leverer cadifai-solidcraft/postgres.");
            };
            PgConnectOptions::new()
                .host(&miljo("DATABASE_VERT", "postgres"))
                .port(miljo("DATABASE_PORT", "5432").parse()?)
                .username(&miljo("DATABASE_BRUKER", "cadifai_solidcraft"))
                .database(&miljo("DATABASE_NAVN", "cadifai_solidcraft"))
                .password(&passord)
        }
    };
    // Databasen kan komme opp etter drengen når raven starter.
    let mut feil = None;
    for _ in 0..30 {
        match PgPoolOptions::new().max_connections(8).acquire_timeout(std::time::Duration::from_secs(5)).connect_with(valg.clone()).await {
            Ok(pool) => return Ok(pool),
            Err(e) => {
                eprintln!("Venter på databasen: {e}");
                feil = Some(e);
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
        }
    }
    Err(anyhow::anyhow!("Fikk ikke kontakt med databasen: {}", feil.map(|e| e.to_string()).unwrap_or_default()))
}

pub async fn migrer(db: &PgPool) -> anyhow::Result<()> {
    for sql in [
        "CREATE TABLE IF NOT EXISTS prosjekt (
            id uuid PRIMARY KEY,
            firma_id bigint NOT NULL,
            navn text NOT NULL,
            opprettet timestamptz NOT NULL DEFAULT now(),
            opprettet_av text NOT NULL,
            opprettet_av_navn text NOT NULL,
            endret timestamptz NOT NULL DEFAULT now(),
            slettet timestamptz
        )",
        "CREATE INDEX IF NOT EXISTS prosjekt_firma ON prosjekt (firma_id) WHERE slettet IS NULL",
        "CREATE TABLE IF NOT EXISTS forslag (
            id uuid PRIMARY KEY,
            prosjekt_id uuid NOT NULL REFERENCES prosjekt (id),
            firma_id bigint NOT NULL,
            oppdrag text NOT NULL,
            -- venter, arbeider, klart, uten_endring, feilet, stoppet, godtatt, forkastet
            status text NOT NULL,
            gren text NOT NULL,
            basis text NOT NULL,
            hode text,
            tittel text NOT NULL DEFAULT '',
            svar text NOT NULL DEFAULT '',
            steg jsonb NOT NULL DEFAULT '[]',
            feil text,
            bestilt_av text NOT NULL,
            bestilt_av_navn text NOT NULL,
            opprettet timestamptz NOT NULL DEFAULT now(),
            ferdig timestamptz,
            avgjort timestamptz,
            flettet text
        )",
        "CREATE INDEX IF NOT EXISTS forslag_prosjekt ON forslag (prosjekt_id, opprettet DESC)",
        "CREATE TABLE IF NOT EXISTS forbruk (
            id bigserial PRIMARY KEY,
            tid timestamptz NOT NULL DEFAULT now(),
            firma_id bigint NOT NULL,
            prosjekt_id uuid,
            forslag_id uuid,
            person text NOT NULL,
            person_navn text NOT NULL DEFAULT '',
            modell text NOT NULL,
            inn_tokens bigint NOT NULL DEFAULT 0,
            ut_tokens bigint NOT NULL DEFAULT 0,
            kostnad_usd double precision,
            ms bigint NOT NULL DEFAULT 0
        )",
        "CREATE INDEX IF NOT EXISTS forbruk_firma ON forbruk (firma_id, tid DESC)",
        "CREATE TABLE IF NOT EXISTS eksport (
            id uuid PRIMARY KEY,
            prosjekt_id uuid NOT NULL REFERENCES prosjekt (id),
            firma_id bigint NOT NULL,
            revisjon text NOT NULL,
            tid timestamptz NOT NULL DEFAULT now(),
            laget_av text NOT NULL,
            laget_av_navn text NOT NULL,
            sha256 text NOT NULL,
            bytes bigint NOT NULL,
            produksjonsklar boolean NOT NULL,
            kontroll jsonb NOT NULL
        )",
        "CREATE INDEX IF NOT EXISTS eksport_prosjekt ON eksport (prosjekt_id, tid DESC)",
        // Systembrukeren til kontakten. Den eier samtalene på disken, så
        // et nummer gis aldri til noen andre.
        "CREATE TABLE IF NOT EXISTS kontakt_bruker (
            uid integer PRIMARY KEY,
            firma_id bigint NOT NULL,
            kontakt text NOT NULL,
            opprettet timestamptz NOT NULL DEFAULT now(),
            UNIQUE (firma_id, kontakt)
        )",
        "CREATE TABLE IF NOT EXISTS samtale (
            id text NOT NULL,
            firma_id bigint NOT NULL,
            kontakt text NOT NULL,
            kontakt_navn text NOT NULL,
            prosjekt_id uuid REFERENCES prosjekt (id),
            tittel text NOT NULL DEFAULT '',
            startet timestamptz NOT NULL,
            sist_brukt timestamptz NOT NULL,
            slettet timestamptz,
            PRIMARY KEY (firma_id, kontakt, id)
        )",
        "CREATE INDEX IF NOT EXISTS samtale_prosjekt ON samtale (prosjekt_id, sist_brukt DESC) WHERE slettet IS NULL",
        // Samtalen kallet hørte til. Tokens og kostnad per samtale regnes ut herfra.
        "ALTER TABLE forbruk ADD COLUMN IF NOT EXISTS samtale_id text",
        "CREATE INDEX IF NOT EXISTS forbruk_samtale ON forbruk (firma_id, person, samtale_id) WHERE samtale_id IS NOT NULL",
    ] {
        sqlx::query(sql).execute(db).await?;
    }
    Ok(())
}

pub async fn rydd_avbrutte(db: &PgPool) -> anyhow::Result<()> {
    sqlx::query("UPDATE forslag SET status = 'feilet', feil = 'Tjenesten ble startet på nytt mens hugren arbeidet.', ferdig = now() WHERE status IN ('venter', 'arbeider')")
        .execute(db)
        .await?;
    Ok(())
}

#[derive(Clone, Debug, Serialize, FromRow)]
pub struct Prosjekt {
    pub id: Uuid,
    pub firma_id: i64,
    pub navn: String,
    pub opprettet: DateTime<Utc>,
    pub opprettet_av_navn: String,
    pub endret: DateTime<Utc>,
}

const PROSJEKT: &str = "id, firma_id, navn, opprettet, opprettet_av_navn, endret";

pub async fn prosjekter(db: &PgPool, firma: i64) -> sqlx::Result<Vec<Prosjekt>> {
    sqlx::query_as(&format!("SELECT {PROSJEKT} FROM prosjekt WHERE firma_id = $1 AND slettet IS NULL ORDER BY endret DESC"))
        .bind(firma)
        .fetch_all(db)
        .await
}

pub async fn prosjekt(db: &PgPool, firma: i64, id: Uuid) -> sqlx::Result<Option<Prosjekt>> {
    sqlx::query_as(&format!("SELECT {PROSJEKT} FROM prosjekt WHERE id = $1 AND firma_id = $2 AND slettet IS NULL"))
        .bind(id)
        .bind(firma)
        .fetch_optional(db)
        .await
}

pub async fn nytt_prosjekt(db: &PgPool, id: Uuid, firma: i64, navn: &str, av: &str, av_navn: &str) -> sqlx::Result<Prosjekt> {
    sqlx::query_as(&format!("INSERT INTO prosjekt (id, firma_id, navn, opprettet_av, opprettet_av_navn) VALUES ($1, $2, $3, $4, $5) RETURNING {PROSJEKT}"))
        .bind(id)
        .bind(firma)
        .bind(navn)
        .bind(av)
        .bind(av_navn)
        .fetch_one(db)
        .await
}

pub async fn endre_prosjekt(db: &PgPool, firma: i64, id: Uuid, navn: &str) -> sqlx::Result<Option<Prosjekt>> {
    sqlx::query_as(&format!("UPDATE prosjekt SET navn = $3, endret = now() WHERE id = $1 AND firma_id = $2 AND slettet IS NULL RETURNING {PROSJEKT}"))
        .bind(id)
        .bind(firma)
        .bind(navn)
        .fetch_optional(db)
        .await
}

pub async fn slett_prosjekt(db: &PgPool, firma: i64, id: Uuid) -> sqlx::Result<bool> {
    let r = sqlx::query("UPDATE prosjekt SET slettet = now() WHERE id = $1 AND firma_id = $2 AND slettet IS NULL").bind(id).bind(firma).execute(db).await?;
    Ok(r.rows_affected() > 0)
}

pub async fn rort(db: &PgPool, id: Uuid) {
    let _ = sqlx::query("UPDATE prosjekt SET endret = now() WHERE id = $1").bind(id).execute(db).await;
}

#[derive(Clone, Debug, Serialize, FromRow)]
pub struct Forslag {
    pub id: Uuid,
    pub prosjekt_id: Uuid,
    pub firma_id: i64,
    pub oppdrag: String,
    pub status: String,
    pub gren: String,
    pub basis: String,
    pub hode: Option<String>,
    pub tittel: String,
    pub svar: String,
    pub steg: Value,
    pub feil: Option<String>,
    pub bestilt_av_navn: String,
    pub opprettet: DateTime<Utc>,
    pub ferdig: Option<DateTime<Utc>>,
    pub avgjort: Option<DateTime<Utc>>,
    pub flettet: Option<String>,
}

const FORSLAG: &str = "id, prosjekt_id, firma_id, oppdrag, status, gren, basis, hode, tittel, svar, steg, feil, bestilt_av_navn, opprettet, ferdig, avgjort, flettet";

pub async fn forslagsliste(db: &PgPool, firma: i64, prosjekt: Uuid) -> sqlx::Result<Vec<Forslag>> {
    sqlx::query_as(&format!("SELECT {FORSLAG} FROM forslag WHERE prosjekt_id = $1 AND firma_id = $2 ORDER BY opprettet DESC LIMIT 50"))
        .bind(prosjekt)
        .bind(firma)
        .fetch_all(db)
        .await
}

pub async fn forslag(db: &PgPool, firma: i64, prosjekt: Uuid, id: Uuid) -> sqlx::Result<Option<Forslag>> {
    sqlx::query_as(&format!("SELECT {FORSLAG} FROM forslag WHERE id = $1 AND prosjekt_id = $2 AND firma_id = $3"))
        .bind(id)
        .bind(prosjekt)
        .bind(firma)
        .fetch_optional(db)
        .await
}

#[allow(clippy::too_many_arguments)]
pub async fn nytt_forslag(db: &PgPool, id: Uuid, prosjekt: Uuid, firma: i64, oppdrag: &str, gren: &str, basis: &str, av: &str, av_navn: &str) -> sqlx::Result<Forslag> {
    sqlx::query_as(&format!(
        "INSERT INTO forslag (id, prosjekt_id, firma_id, oppdrag, status, gren, basis, hode, bestilt_av, bestilt_av_navn) VALUES ($1, $2, $3, $4, 'venter', $5, $6, $6, $7, $8) RETURNING {FORSLAG}"
    ))
    .bind(id)
    .bind(prosjekt)
    .bind(firma)
    .bind(oppdrag)
    .bind(gren)
    .bind(basis)
    .bind(av)
    .bind(av_navn)
    .fetch_one(db)
    .await
}

/// Én jobb om gangen per prosjekt.
pub async fn forslag_i_arbeid(db: &PgPool, prosjekt: Uuid) -> sqlx::Result<bool> {
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM forslag WHERE prosjekt_id = $1 AND status IN ('venter', 'arbeider')").bind(prosjekt).fetch_one(db).await?;
    Ok(n > 0)
}

pub async fn forslag_status(db: &PgPool, id: Uuid, status: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE forslag SET status = $2 WHERE id = $1").bind(id).bind(status).execute(db).await?;
    Ok(())
}

pub async fn forslag_steg(db: &PgPool, id: Uuid, steg: &Value) -> sqlx::Result<()> {
    sqlx::query("UPDATE forslag SET steg = steg || $2::jsonb WHERE id = $1").bind(id).bind(Value::Array(vec![steg.clone()])).execute(db).await?;
    Ok(())
}

pub async fn forslag_hode(db: &PgPool, id: Uuid, hode: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE forslag SET hode = $2 WHERE id = $1").bind(id).bind(hode).execute(db).await?;
    Ok(())
}

pub async fn forslag_tittel(db: &PgPool, id: Uuid, tittel: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE forslag SET tittel = $2 WHERE id = $1").bind(id).bind(tittel).execute(db).await?;
    Ok(())
}

pub async fn forslag_ferdig(db: &PgPool, id: Uuid, status: &str, svar: &str, feil: Option<&str>) -> sqlx::Result<()> {
    sqlx::query("UPDATE forslag SET status = $2, svar = $3, feil = $4, ferdig = now() WHERE id = $1").bind(id).bind(status).bind(svar).bind(feil).execute(db).await?;
    Ok(())
}

/// Avgjørelsen til kunden. Bare et forslag som er klart, kan avgjøres,
/// og bare én gang.
pub async fn forslag_avgjort(db: &PgPool, id: Uuid, status: &str, flettet: Option<&str>) -> sqlx::Result<bool> {
    let r = sqlx::query("UPDATE forslag SET status = $2, flettet = $3, avgjort = now() WHERE id = $1 AND status IN ('klart', 'uten_endring', 'feilet', 'stoppet')")
        .bind(id)
        .bind(status)
        .bind(flettet)
        .execute(db)
        .await?;
    Ok(r.rows_affected() > 0)
}

#[allow(clippy::too_many_arguments)]
pub async fn logg_forbruk(db: &PgPool, firma: i64, prosjekt: Option<Uuid>, forslag: Option<Uuid>, samtale: Option<&str>, person: &str, person_navn: &str, modell: &str, inn: i64, ut: i64, kostnad: Option<f64>, ms: i64) {
    let r = sqlx::query("INSERT INTO forbruk (firma_id, prosjekt_id, forslag_id, person, person_navn, modell, inn_tokens, ut_tokens, kostnad_usd, ms, samtale_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)")
        .bind(firma)
        .bind(prosjekt)
        .bind(forslag)
        .bind(person)
        .bind(person_navn)
        .bind(modell)
        .bind(inn)
        .bind(ut)
        .bind(kostnad)
        .bind(ms)
        .bind(samtale)
        .execute(db)
        .await;
    if let Err(e) = r {
        eprintln!("Forbruk: kallet ble ikke loggført: {e}");
    }
}

/// Tokens firmaet har brukt i denne kalendermåneden (norsk tid).
pub async fn tokens_denne_maaneden(db: &PgPool, firma: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT coalesce(sum(inn_tokens + ut_tokens), 0)::bigint FROM forbruk WHERE firma_id = $1 AND tid >= date_trunc('month', now() AT TIME ZONE 'Europe/Oslo') AT TIME ZONE 'Europe/Oslo'")
        .bind(firma)
        .fetch_one(db)
        .await
}

#[derive(Serialize, FromRow)]
pub struct ForbrukMaaned {
    pub maaned: String,
    pub kall: i64,
    pub inn_tokens: i64,
    pub ut_tokens: i64,
    pub kostnad_usd: Option<f64>,
}

pub async fn forbruk_per_maaned(db: &PgPool, firma: i64) -> sqlx::Result<Vec<ForbrukMaaned>> {
    sqlx::query_as(
        "SELECT to_char(tid AT TIME ZONE 'Europe/Oslo', 'YYYY-MM') AS maaned, count(*)::bigint AS kall,
                coalesce(sum(inn_tokens), 0)::bigint AS inn_tokens, coalesce(sum(ut_tokens), 0)::bigint AS ut_tokens, sum(kostnad_usd) AS kostnad_usd
         FROM forbruk WHERE firma_id = $1 GROUP BY 1 ORDER BY 1 DESC LIMIT 12",
    )
    .bind(firma)
    .fetch_all(db)
    .await
}

#[derive(Serialize, FromRow)]
pub struct ForbrukJobb {
    pub forslag_id: Option<Uuid>,
    pub prosjekt: Option<String>,
    pub oppdrag: Option<String>,
    pub person_navn: String,
    pub modell: String,
    pub tid: DateTime<Utc>,
    pub kall: i64,
    pub inn_tokens: i64,
    pub ut_tokens: i64,
    pub kostnad_usd: Option<f64>,
}

pub async fn forbruk_per_jobb(db: &PgPool, firma: i64) -> sqlx::Result<Vec<ForbrukJobb>> {
    sqlx::query_as(
        "SELECT f.forslag_id, p.navn AS prosjekt, s.oppdrag, max(f.person_navn) AS person_navn, max(f.modell) AS modell, max(f.tid) AS tid,
                count(*)::bigint AS kall, coalesce(sum(f.inn_tokens), 0)::bigint AS inn_tokens, coalesce(sum(f.ut_tokens), 0)::bigint AS ut_tokens,
                sum(f.kostnad_usd) AS kostnad_usd
         FROM forbruk f LEFT JOIN prosjekt p ON p.id = f.prosjekt_id LEFT JOIN forslag s ON s.id = f.forslag_id
         WHERE f.firma_id = $1 GROUP BY f.forslag_id, p.navn, s.oppdrag ORDER BY max(f.tid) DESC LIMIT 50",
    )
    .bind(firma)
    .fetch_all(db)
    .await
}

#[derive(Clone, Serialize, FromRow)]
pub struct Eksport {
    pub id: Uuid,
    pub prosjekt_id: Uuid,
    pub revisjon: String,
    pub tid: DateTime<Utc>,
    pub laget_av_navn: String,
    pub sha256: String,
    pub bytes: i64,
    pub produksjonsklar: bool,
    pub kontroll: Value,
}

const EKSPORT: &str = "id, prosjekt_id, revisjon, tid, laget_av_navn, sha256, bytes, produksjonsklar, kontroll";

#[allow(clippy::too_many_arguments)]
pub async fn ny_eksport(db: &PgPool, id: Uuid, prosjekt: Uuid, firma: i64, revisjon: &str, av: &str, av_navn: &str, sha256: &str, bytes: i64, produksjonsklar: bool, kontroll: &Value) -> sqlx::Result<Eksport> {
    sqlx::query_as(&format!(
        "INSERT INTO eksport (id, prosjekt_id, firma_id, revisjon, laget_av, laget_av_navn, sha256, bytes, produksjonsklar, kontroll) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING {EKSPORT}"
    ))
    .bind(id)
    .bind(prosjekt)
    .bind(firma)
    .bind(revisjon)
    .bind(av)
    .bind(av_navn)
    .bind(sha256)
    .bind(bytes)
    .bind(produksjonsklar)
    .bind(kontroll)
    .fetch_one(db)
    .await
}

pub async fn eksporter(db: &PgPool, firma: i64, prosjekt: Uuid) -> sqlx::Result<Vec<Eksport>> {
    sqlx::query_as(&format!("SELECT {EKSPORT} FROM eksport WHERE prosjekt_id = $1 AND firma_id = $2 ORDER BY tid DESC LIMIT 50"))
        .bind(prosjekt)
        .bind(firma)
        .fetch_all(db)
        .await
}

pub async fn eksport(db: &PgPool, firma: i64, prosjekt: Uuid, id: Uuid) -> sqlx::Result<Option<Eksport>> {
    sqlx::query_as(&format!("SELECT {EKSPORT} FROM eksport WHERE id = $1 AND prosjekt_id = $2 AND firma_id = $3"))
        .bind(id)
        .bind(prosjekt)
        .bind(firma)
        .fetch_optional(db)
        .await
}

/// Systembrukeren til kontakten i firmaet: den samme hver gang.
pub async fn kontakt_bruker(db: &PgPool, firma: i64, kontakt: &str, forste: u32, siste: u32) -> anyhow::Result<u32> {
    let mut tx = db.begin().await?;
    // Én om gangen, så to nye kontakter ikke får det samme nummeret.
    sqlx::query("LOCK TABLE kontakt_bruker IN EXCLUSIVE MODE").execute(&mut *tx).await?;
    let har: Option<i32> = sqlx::query_scalar("SELECT uid FROM kontakt_bruker WHERE firma_id = $1 AND kontakt = $2").bind(firma).bind(kontakt).fetch_optional(&mut *tx).await?;
    let uid = match har {
        Some(uid) => uid,
        None => {
            let uid: i32 = sqlx::query_scalar("SELECT coalesce(max(uid) + 1, $1) FROM kontakt_bruker").bind(forste as i32).fetch_one(&mut *tx).await?;
            anyhow::ensure!(uid <= siste as i32, "alle systembrukerne er delt ut");
            sqlx::query("INSERT INTO kontakt_bruker (uid, firma_id, kontakt) VALUES ($1, $2, $3)").bind(uid).bind(firma).bind(kontakt).execute(&mut *tx).await?;
            uid
        }
    };
    tx.commit().await?;
    Ok(u32::try_from(uid)?)
}

pub async fn uid_til(db: &PgPool, firma: i64, kontakt: &str) -> sqlx::Result<Option<u32>> {
    let uid: Option<i32> = sqlx::query_scalar("SELECT uid FROM kontakt_bruker WHERE firma_id = $1 AND kontakt = $2").bind(firma).bind(kontakt).fetch_optional(db).await?;
    Ok(uid.and_then(|u| u32::try_from(u).ok()))
}

#[derive(Serialize, FromRow)]
pub struct Samtale {
    pub id: String,
    pub kontakt: String,
    pub kontakt_navn: String,
    pub tittel: String,
    pub startet: DateTime<Utc>,
    pub sist_brukt: DateTime<Utc>,
    pub tokens: i64,
    pub kostnad_usd: Option<f64>,
}

/// Samtalene i firmaet som gjelder prosjektet, den sist brukte først.
pub async fn samtaler(db: &PgPool, firma: i64, prosjekt: Uuid) -> sqlx::Result<Vec<Samtale>> {
    sqlx::query_as(
        "SELECT s.id, s.kontakt, s.kontakt_navn, s.tittel, s.startet, s.sist_brukt, coalesce(f.tokens, 0)::bigint AS tokens, f.kostnad AS kostnad_usd
         FROM samtale s LEFT JOIN LATERAL (
            SELECT sum(inn_tokens + ut_tokens) AS tokens, sum(kostnad_usd) AS kostnad FROM forbruk WHERE firma_id = s.firma_id AND person = s.kontakt AND samtale_id = s.id
         ) f ON true
         WHERE s.firma_id = $1 AND s.prosjekt_id = $2 AND s.slettet IS NULL ORDER BY s.sist_brukt DESC LIMIT 200",
    )
    .bind(firma)
    .bind(prosjekt)
    .fetch_all(db)
    .await
}

/// Fører samtalen inn, eller oppdaterer tittelen og tiden. Prosjektet
/// settes én gang.
#[allow(clippy::too_many_arguments)]
pub async fn samtale_sett(db: &PgPool, id: &str, firma: i64, kontakt: &str, navn: &str, prosjekt: Option<Uuid>, tittel: &str, sist: DateTime<Utc>) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO samtale (id, firma_id, kontakt, kontakt_navn, prosjekt_id, tittel, startet, sist_brukt) VALUES ($1, $2, $3, $4, $5, $6, $7, $7)
         ON CONFLICT (firma_id, kontakt, id) DO UPDATE SET tittel = excluded.tittel, sist_brukt = excluded.sist_brukt, kontakt_navn = excluded.kontakt_navn,
            prosjekt_id = coalesce(samtale.prosjekt_id, excluded.prosjekt_id)
         WHERE samtale.tittel <> excluded.tittel OR samtale.sist_brukt <> excluded.sist_brukt OR samtale.prosjekt_id IS NULL",
    )
    .bind(id)
    .bind(firma)
    .bind(kontakt)
    .bind(navn)
    .bind(prosjekt)
    .bind(tittel)
    .bind(sist)
    .execute(db)
    .await?;
    Ok(())
}

/// Prosjektet samtalen gjelder. En samtale uten får det som er åpent.
pub async fn samtale_prosjekt(db: &PgPool, id: &str, firma: i64, kontakt: &str, navn: &str, aapent: Uuid) -> sqlx::Result<Uuid> {
    sqlx::query_scalar(
        "INSERT INTO samtale (id, firma_id, kontakt, kontakt_navn, prosjekt_id, startet, sist_brukt) VALUES ($1, $2, $3, $4, $5, now(), now())
         ON CONFLICT (firma_id, kontakt, id) DO UPDATE SET prosjekt_id = coalesce(samtale.prosjekt_id, excluded.prosjekt_id) RETURNING prosjekt_id",
    )
    .bind(id)
    .bind(firma)
    .bind(kontakt)
    .bind(navn)
    .bind(aapent)
    .fetch_one(db)
    .await
}

pub async fn samtale_slettet(db: &PgPool, id: &str, firma: i64, kontakt: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE samtale SET slettet = now() WHERE id = $1 AND firma_id = $2 AND kontakt = $3").bind(id).bind(firma).bind(kontakt).execute(db).await?;
    Ok(())
}
