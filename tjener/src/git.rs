//! Git er kjernen: ett bart repo per prosjekt, med designet i
//! `design.json`.
//!
//! - Hver lagring er en commit på `main`, skrevet med rørleggerkommandoene
//!   (`hash-object`, `mktree`, `commit-tree`, `update-ref`). `update-ref`
//!   får den forrige commiten med, så to lagringer samtidig aldri
//!   skriver over hverandre: den siste får beskjed.
//! - Historikken skrives aldri om. Å tilbakestille er en ny commit med
//!   innholdet fra en eldre.
//! - Hugren arbeider i et eget arbeidstre på grenen `forslag/<id>`.
//!   Tjeneren eier Git: hugren når det bare gjennom verktøyene i `mcp.rs`.
//!
//! Repoene ligger i `/data/prosjekter/<firma>/<prosjekt>.git`.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
};

use anyhow::{anyhow, bail, Context};
use chrono::{DateTime, Utc};
use serde::Serialize;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::App;

/// Fila designet ligger i, i hvert prosjektrepo.
pub const FIL: &str = "design.json";
const NULL: &str = "0000000000000000000000000000000000000000";

pub struct Forfatter {
    pub navn: String,
    pub epost: String,
}

impl Forfatter {
    /// Personen fra Kontakter. E-postadressen til personen lagres ikke:
    /// adressen i Git er id-en hos Kontakter.
    pub fn person(navn: &str, id: &str) -> Forfatter {
        Forfatter { navn: rens(navn), epost: format!("{}@kontakter.kode15.app", rens(id).replace(' ', "")) }
    }

    pub fn hugr() -> Forfatter {
        Forfatter { navn: "Hugr (Cadifai SolidCraft)".into(), epost: "hugr@cadifai-solidcraft.kode15.app".into() }
    }
}

fn rens(s: &str) -> String {
    let t: String = s.chars().filter(|c| !c.is_control() && *c != '<' && *c != '>').collect();
    let t = t.trim();
    if t.is_empty() {
        "Ukjent".into()
    } else {
        t.to_string()
    }
}

pub fn repo(app: &App, firma: i64, prosjekt: Uuid) -> PathBuf {
    app.o.data.join("prosjekter").join(firma.to_string()).join(format!("{prosjekt}.git"))
}

pub fn arbeidstre(app: &App, forslag: Uuid) -> PathBuf {
    app.o.data.join("arbeid").join(forslag.to_string())
}

pub fn er_sha(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

struct Ut {
    kode: i32,
    ut: Vec<u8>,
    feil: String,
}

impl Ut {
    fn tekst(&self) -> String {
        String::from_utf8_lossy(&self.ut).trim().to_string()
    }
}

async fn kjor(args: &[&str], inn: Option<&[u8]>, forfatter: Option<&Forfatter>) -> anyhow::Result<Ut> {
    let mut k = tokio::process::Command::new("git");
    k.args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C.UTF-8")
        .env("GIT_COMMITTER_NAME", "Cadifai SolidCraft")
        .env("GIT_COMMITTER_EMAIL", "cadifai-solidcraft@kode15.app")
        .stdin(if inn.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(f) = forfatter {
        k.env("GIT_AUTHOR_NAME", &f.navn).env("GIT_AUTHOR_EMAIL", &f.epost);
    } else {
        k.env("GIT_AUTHOR_NAME", "Cadifai SolidCraft").env("GIT_AUTHOR_EMAIL", "cadifai-solidcraft@kode15.app");
    }
    let mut barn = k.spawn().context("git startet ikke")?;
    if let Some(data) = inn {
        let mut stdin = barn.stdin.take().unwrap();
        stdin.write_all(data).await?;
        drop(stdin);
    }
    let ut = barn.wait_with_output().await?;
    Ok(Ut { kode: ut.status.code().unwrap_or(-1), ut: ut.stdout, feil: String::from_utf8_lossy(&ut.stderr).trim().to_string() })
}

async fn ok(args: &[&str], inn: Option<&[u8]>, forfatter: Option<&Forfatter>) -> anyhow::Result<Ut> {
    let ut = kjor(args, inn, forfatter).await?;
    if ut.kode != 0 {
        bail!("git {}: {}", args.iter().find(|a| !a.starts_with('-') && !a.starts_with('/')).unwrap_or(&""), ut.feil);
    }
    Ok(ut)
}

fn gd(repo: &Path) -> String {
    format!("--git-dir={}", repo.display())
}

pub async fn opprett(repo: &Path) -> anyhow::Result<()> {
    if let Some(mappe) = repo.parent() {
        tokio::fs::create_dir_all(mappe).await?;
    }
    ok(&["init", "--quiet", "--bare", "--initial-branch=main", &repo.to_string_lossy()], None, None).await?;
    Ok(())
}

/// Commiten grenen peker på. `None` for et prosjekt uten lagringer.
pub async fn hode(repo: &Path, gren: &str) -> anyhow::Result<Option<String>> {
    let ut = kjor(&[&gd(repo), "rev-parse", "--verify", "--quiet", &format!("refs/heads/{gren}^{{commit}}")], None, None).await?;
    Ok((ut.kode == 0).then(|| ut.tekst()).filter(|s| er_sha(s)))
}

/// Sant når `rev` er en commit i repoet.
pub async fn finnes(repo: &Path, rev: &str) -> bool {
    er_sha(rev) && kjor(&[&gd(repo), "cat-file", "-e", &format!("{rev}^{{commit}}")], None, None).await.is_ok_and(|u| u.kode == 0)
}

pub async fn tre(repo: &Path, rev: &str) -> anyhow::Result<String> {
    Ok(ok(&[&gd(repo), "rev-parse", "--verify", &format!("{rev}^{{tree}}")], None, None).await?.tekst())
}

/// Grenen flyttet seg mens vi arbeidet: noen andre lagret først.
#[derive(Debug)]
pub struct Flyttet;

/// Lager en commit av et tre og flytter grenen dit, hvis grenen fortsatt
/// står der vi tror (`forventet`).
pub async fn commit_tre(repo: &Path, gren: &str, forventet: Option<&str>, foreldre: &[&str], tre: &str, forfatter: &Forfatter, melding: &str) -> anyhow::Result<Result<String, Flyttet>> {
    let g = gd(repo);
    let mut args = vec![g.as_str(), "commit-tree", tre, "-F", "-"];
    for f in foreldre {
        args.push("-p");
        args.push(f);
    }
    let ny = ok(&args, Some(melding.as_bytes()), Some(forfatter)).await?.tekst();
    let flytt = kjor(&[&g, "update-ref", &format!("refs/heads/{gren}"), &ny, forventet.unwrap_or(NULL)], None, None).await?;
    if flytt.kode != 0 {
        return Ok(Err(Flyttet));
    }
    Ok(Ok(ny))
}

/// Lagrer designet som en ny commit på grenen.
pub async fn commit(repo: &Path, gren: &str, forventet: Option<&str>, tekst: &[u8], forfatter: &Forfatter, melding: &str) -> anyhow::Result<Result<String, Flyttet>> {
    let g = gd(repo);
    let blob = ok(&[&g, "hash-object", "-w", "--stdin"], Some(tekst), None).await?.tekst();
    let tre = ok(&[&g, "mktree"], Some(format!("100644 blob {blob}\t{FIL}\n").as_bytes()), None).await?.tekst();
    let foreldre: Vec<&str> = forventet.into_iter().collect();
    commit_tre(repo, gren, forventet, &foreldre, &tre, forfatter, melding).await
}

#[derive(Clone, Debug, Serialize)]
pub struct Revisjon {
    pub id: String,
    pub kort: String,
    pub foreldre: Vec<String>,
    pub forfatter: String,
    pub tid: DateTime<Utc>,
    pub melding: String,
    pub detaljer: String,
    /// Et godtatt forslag: commiten har to foreldre.
    pub fletting: bool,
    /// Lagt inn av hugren.
    pub hugr: bool,
}

/// Revisjonene fra `fra` og bakover, nyeste først. `stopp` er commiten
/// lista stopper foran (for et forslag: der grenen tok av fra `main`).
pub async fn logg(repo: &Path, fra: &str, stopp: Option<&str>, forste_forelder: bool) -> anyhow::Result<Vec<Revisjon>> {
    let g = gd(repo);
    let omfang = match stopp {
        Some(s) => format!("{s}..{fra}"),
        None => fra.to_string(),
    };
    let mut args = vec![g.as_str(), "log", "-n", "1000", "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%aI%x1f%B%x1e"];
    if forste_forelder {
        args.push("--first-parent");
    }
    args.push(&omfang);
    args.push("--");
    let ut = ok(&args, None, None).await?;
    let tekst = String::from_utf8_lossy(&ut.ut);
    let mut liste = Vec::new();
    for post in tekst.split('\x1e') {
        let felt: Vec<&str> = post.trim_start_matches('\n').splitn(6, '\x1f').collect();
        let [id, foreldre, navn, epost, tid, melding] = felt.as_slice() else { continue };
        let foreldre: Vec<String> = foreldre.split_whitespace().map(String::from).collect();
        let (forste, resten) = melding.trim().split_once('\n').unwrap_or((melding.trim(), ""));
        liste.push(Revisjon {
            id: id.to_string(),
            kort: id.chars().take(8).collect(),
            fletting: foreldre.len() > 1,
            foreldre,
            forfatter: navn.to_string(),
            tid: DateTime::parse_from_rfc3339(tid).map(|t| t.with_timezone(&Utc)).unwrap_or_default(),
            melding: forste.to_string(),
            detaljer: resten.trim().to_string(),
            hugr: epost.starts_with("hugr@"),
        });
    }
    Ok(liste)
}

/// Designet slik det var i en revisjon.
pub async fn les(repo: &Path, rev: &str) -> anyhow::Result<Vec<u8>> {
    if !er_sha(rev) {
        bail!("ugyldig revisjon");
    }
    Ok(ok(&[&gd(repo), "cat-file", "blob", &format!("{rev}:{FIL}")], None, None).await?.ut)
}

/// Tekstdiffen av designet mellom to revisjoner, slik `git diff` skriver den.
pub async fn diff(repo: &Path, fra: &str, til: &str) -> anyhow::Result<String> {
    if !er_sha(fra) || !er_sha(til) {
        bail!("ugyldig revisjon");
    }
    let ut = ok(&[&gd(repo), "diff", "--no-color", "--no-ext-diff", "-U3", fra, til, "--", FIL], None, None).await?;
    Ok(String::from_utf8_lossy(&ut.ut).into_owned())
}

/// Et arbeidstre på en ny gren, for én jobb hos hugren.
pub async fn arbeidstre_ny(repo: &Path, sti: &Path, gren: &str, basis: &str) -> anyhow::Result<()> {
    let g = gd(repo);
    let _ = kjor(&[&g, "worktree", "prune"], None, None).await;
    ok(&[&g, "worktree", "add", "--quiet", "-b", gren, &sti.to_string_lossy(), basis], None, None).await?;
    Ok(())
}

/// Committer designet i arbeidstreet. `None` når ingenting er endret.
pub async fn arbeidstre_commit(sti: &Path, forfatter: &Forfatter, melding: &str) -> anyhow::Result<Option<String>> {
    let c = sti.to_string_lossy();
    ok(&["-C", &c, "add", "--", FIL], None, None).await?;
    if kjor(&["-C", &c, "diff", "--cached", "--quiet"], None, None).await?.kode == 0 {
        return Ok(None);
    }
    ok(&["-C", &c, "commit", "--quiet", "--no-gpg-sign", "-F", "-"], Some(melding.as_bytes()), Some(forfatter)).await?;
    Ok(Some(ok(&["-C", &c, "rev-parse", "HEAD"], None, None).await?.tekst()))
}

pub async fn arbeidstre_fjern(repo: &Path, sti: &Path) {
    let g = gd(repo);
    let _ = kjor(&[&g, "worktree", "remove", "--force", &sti.to_string_lossy()], None, None).await;
    let _ = tokio::fs::remove_dir_all(sti).await;
    let _ = kjor(&[&g, "worktree", "prune"], None, None).await;
}

pub async fn gren_slett(repo: &Path, gren: &str) -> anyhow::Result<()> {
    ok(&[&gd(repo), "update-ref", "-d", &format!("refs/heads/{gren}")], None, None).await?;
    Ok(())
}

/// Treet av å flette `b` inn i `a`. `None` når de to har endret det samme.
pub async fn flett_tre(repo: &Path, a: &str, b: &str) -> anyhow::Result<Option<String>> {
    let ut = kjor(&[&gd(repo), "merge-tree", "--write-tree", a, b], None, None).await?;
    match ut.kode {
        0 => ut.tekst().lines().next().map(|l| l.trim().to_string()).filter(|s| er_sha(s)).map(Some).ok_or_else(|| anyhow!("git merge-tree ga ikke et tre")),
        1 => Ok(None),
        _ => bail!("git merge-tree: {}", ut.feil),
    }
}

/// Arbeidstrær som ble liggende da tjeneren stoppet. Jobbene deres er
/// merket som feilet (`db::rydd_avbrutte`), og grenene står igjen.
pub async fn rydd_arbeid(app: &App) {
    let mappe = app.o.data.join("arbeid");
    if let Ok(mut innhold) = tokio::fs::read_dir(&mappe).await {
        while let Ok(Some(e)) = innhold.next_entry().await {
            let _ = tokio::fs::remove_dir_all(e.path()).await;
        }
    }
}
