//! Forelderen: den lille prosessen som beholder root.
//!
//! Tjeneren gir fra seg root ved oppstart (`main.rs`) og kan da ikke
//! starte prosesser som andre brukere. Programmet deler seg derfor i to
//! før noe annet skjer. Barnet blir tjeneren. Forelderen kan bare to
//! ting: starte og stoppe code-serveren til en kontakt. Den leser ingen
//! hemmeligheter, lytter ikke på nettet og har én tråd.
//!
//! - Nettet stenges for øktbrukerne før noen økt kan starte. Går ikke
//!   det, starter ingen økter.
//! - En økt eier mappene sine og kan legge symlenker i dem. Root skriver
//!   derfor aldri der. Forelderen lager mappene i foreldremapper bare root
//!   eier, og økten skriver filene sine selv, som sin egen bruker (`okt`).
//! - Det økten skal skrive, sendes på stdin. Argumentene til en prosess
//!   kan leses av alle i containeren, og merket til økten er hemmelig.

use std::{
    collections::{BTreeMap, HashMap},
    io::{ErrorKind, Read, Write},
    os::unix::{
        fs::{lchown, PermissionsExt},
        net::UnixStream,
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use anyhow::{bail, ensure, Context};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::miljo;

/// Området systembrukerne til kontaktene ligger i.
pub const FORSTE_UID: u32 = 20000;
pub const SISTE_UID: u32 = 29999;

/// Tak på prosesser og tråder for én kontakt.
const MAKS_PROSESSER: libc::rlim_t = 1024;
/// En bestilling er innstillingene til én økt. Større enn dette er feil.
const MAKS_BESTILLING: usize = 4 * 1024 * 1024;

static STOPP: AtomicBool = AtomicBool::new(false);

/// Det tjeneren ber forelderen om, én JSON-linje per bestilling.
#[derive(Serialize, Deserialize)]
#[serde(tag = "hva", rename_all = "lowercase")]
pub enum Bestilling {
    Start { uid: u32, firma: i64, kontakt: String, oppsett: Oppsett },
    Stopp { uid: u32 },
}

/// Det økten skriver selv før den blir til code-server.
#[derive(Serialize, Deserialize, Default)]
pub struct Oppsett {
    /// Full sti → innhold.
    pub filer: BTreeMap<PathBuf, String>,
    /// Mapper som kopieres inn: fra → til. Målet tømmes først.
    pub mapper: Vec<(PathBuf, PathBuf)>,
}

/// Mappene til en økt. Tjeneren og forelderen må være enige om dem.
pub struct Mapper {
    pub hjem: PathBuf,
    /// Kommandoene fra tjeneren til utvidelsen, og svarene.
    pub bro: PathBuf,
    pub lager: PathBuf,
    pub kjor: PathBuf,
}

pub fn mapper(uid: u32, firma: i64, kontakt: &str) -> Mapper {
    let okt = Path::new("/okt").join(uid.to_string());
    Mapper {
        hjem: okt.join("hjem"),
        bro: okt.join("bro"),
        lager: PathBuf::from(miljo("SAMTALER", "/samtaler")).join(firma.to_string()).join(kontakt),
        kjor: Path::new("/run/okt").join(uid.to_string()),
    }
}

fn gyldig_uid(uid: u32) -> bool {
    (FORSTE_UID..=SISTE_UID).contains(&uid)
}

/// Id-en til kontakten blir et mappenavn.
pub fn gyldig_kontakt(k: &str) -> bool {
    !k.is_empty() && k.len() <= 64 && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Øktbrukerne når bare tjeneren på 127.0.0.1. Internett, Øst-Vest,
/// Postgres og DNS avvises.
fn nettregler(port: u16) -> String {
    format!(
        "table inet okt\ndelete table inet okt\ntable inet okt {{\n  chain ut {{\n    type filter hook output priority 0; policy accept;\n    \
         meta skuid {FORSTE_UID}-{SISTE_UID} ip daddr 127.0.0.1 oifname \"lo\" tcp dport {port} accept\n    \
         meta skuid {FORSTE_UID}-{SISTE_UID} reject\n  }}\n}}\n"
    )
}

fn steng_nettet(port: u16) -> anyhow::Result<()> {
    let mut nft = Command::new("nft").args(["-f", "-"]).stdin(Stdio::piped()).spawn().context("nft")?;
    nft.stdin.take().context("nft")?.write_all(nettregler(port).as_bytes())?;
    let status = nft.wait()?;
    ensure!(status.success(), "nft svarte {status}");
    Ok(())
}

/// Lager en mappe i en foreldremappe bare root eier.
fn mappe(sti: &Path, uid: u32, gid: u32, rettigheter: u32) -> anyhow::Result<()> {
    match std::fs::create_dir(sti) {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e).with_context(|| sti.display().to_string()),
        _ => {}
    }
    ensure!(std::fs::symlink_metadata(sti)?.is_dir(), "{} er ikke en mappe", sti.display());
    lchown(sti, Some(uid), Some(gid)).with_context(|| sti.display().to_string())?;
    std::fs::set_permissions(sti, std::fs::Permissions::from_mode(rettigheter)).with_context(|| sti.display().to_string())
}

/// Sender et signal til alt kontakten kjører, også det som har løsrevet
/// seg. Et barn går over til kontakten og signaliserer «alle»: da rekker
/// det bare prosessene til den samme brukeren.
fn signal_til(uid: u32, signal: libc::c_int) {
    if !gyldig_uid(uid) {
        return;
    }
    // SAFETY: forelderen har én tråd, og barnet gjør bare systemkall.
    unsafe {
        let pid = libc::fork();
        if pid == 0 {
            // Uten byttet ville «alle» vært hele containeren.
            if libc::setgroups(0, std::ptr::null()) != 0 || libc::setgid(uid) != 0 || libc::setuid(uid) != 0 || libc::getuid() != uid || libc::geteuid() != uid {
                libc::_exit(1);
            }
            libc::kill(-1, signal);
            libc::_exit(0);
        }
        if pid > 0 {
            let mut status = 0;
            while libc::waitpid(pid, &mut status, 0) < 0 && std::io::Error::last_os_error().kind() == ErrorKind::Interrupted {}
        }
    }
}

struct Forelder {
    okter: HashMap<u32, Child>,
    tjener_gid: u32,
}

impl Forelder {
    fn lever(&mut self, uid: u32) -> bool {
        self.okter.get_mut(&uid).is_some_and(|b| matches!(b.try_wait(), Ok(None)))
    }

    fn start(&mut self, uid: u32, firma: i64, kontakt: &str, oppsett: &Oppsett) -> anyhow::Result<&'static str> {
        ensure!(gyldig_uid(uid), "brukeren {uid} er utenfor området");
        ensure!(firma > 0 && gyldig_kontakt(kontakt), "ugyldig firma eller kontakt");
        if self.lever(uid) {
            return Ok("gaar");
        }
        self.stopp(uid);

        let m = mapper(uid, firma, kontakt);
        let gid = self.tjener_gid;
        let samtaler = m.lager.parent().and_then(Path::parent).context("lageret")?;
        for rot in [Path::new("/okt"), Path::new("/run/okt")] {
            mappe(rot, 0, 0, 0o711)?;
        }
        // Backupen går som brukeren til tjeneren (ops/backup.sh) og må kunne
        // liste lageret. Øktene kan ikke det.
        mappe(samtaler, 0, gid, 0o751)?;
        mappe(m.lager.parent().context("lageret")?, 0, gid, 0o751)?;
        mappe(m.hjem.parent().context("hjemmet")?, 0, 0, 0o711)?;
        // En sokkel fra forrige gang ville sperret for den nye.
        match std::fs::remove_dir_all(&m.kjor) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        // Kontakten eier mappene, og tjeneren kommer inn gjennom gruppen.
        // Andre kontakter kommer ikke inn.
        for sti in [&m.hjem, &m.lager, &m.kjor] {
            mappe(sti, uid, gid, 0o750)?;
        }
        mappe(&m.bro, uid, gid, 0o770)?;

        let mut barn = Command::new(std::env::current_exe()?)
            .arg("okt")
            .arg(&m.kjor)
            .arg(&m.hjem)
            .env_clear()
            .env("PATH", "/usr/local/bin:/usr/bin:/bin")
            .env("HOME", &m.hjem)
            .env("LANG", "C.UTF-8")
            .env("TZ", miljo("TZ", "Europe/Oslo"))
            .env("CADIFAI_HJEM", &m.bro)
            .env("UTVIDELSER", miljo("UTVIDELSER", "/opt/utvidelser"))
            .current_dir("/")
            .stdin(Stdio::piped())
            // Egen gruppe, ikke tjenerens. Uten tilleggsgrupper: det gjør
            // `uid` når den kalles som root.
            .gid(uid)
            .uid(uid)
            .process_group(0)
            .spawn()
            .context("økten")?;
        let sendt = barn.stdin.take().context("økten")?.write_all(&serde_json::to_vec(oppsett)?);
        self.okter.insert(uid, barn);
        if let Err(e) = sendt {
            self.stopp(uid);
            bail!("økten tok ikke imot oppsettet: {e}");
        }
        Ok("startet")
    }

    fn stopp(&mut self, uid: u32) {
        signal_til(uid, libc::SIGTERM);
        if let Some(mut barn) = self.okter.remove(&uid) {
            let frist = Instant::now() + Duration::from_secs(2);
            while matches!(barn.try_wait(), Ok(None)) && Instant::now() < frist {
                std::thread::sleep(Duration::from_millis(50));
            }
            signal_til(uid, libc::SIGKILL);
            let _ = barn.wait();
        } else {
            signal_til(uid, libc::SIGKILL);
        }
    }

    fn utfor(&mut self, linje: &[u8]) -> Value {
        let svar = match serde_json::from_slice::<Bestilling>(linje) {
            Ok(Bestilling::Start { uid, firma, kontakt, oppsett }) => self.start(uid, firma, &kontakt, &oppsett),
            Ok(Bestilling::Stopp { uid }) if gyldig_uid(uid) => {
                self.stopp(uid);
                Ok("stoppet")
            }
            Ok(Bestilling::Stopp { uid }) => Err(anyhow::anyhow!("brukeren {uid} er utenfor området")),
            Err(e) => Err(anyhow::anyhow!("bestillingen lot seg ikke lese: {e}")),
        };
        match svar {
            Ok(s) => json!({ "ok": true, "svar": s }),
            Err(e) => {
                eprintln!("Forelder: {e:#}");
                json!({ "ok": false, "feil": format!("{e:#}") })
            }
        }
    }
}

extern "C" fn paa_signal(_: libc::c_int) {
    STOPP.store(true, Ordering::Relaxed);
}

/// Koden til tjeneren når den er ferdig, ellers `None`.
fn tjener_ferdig(pid: libc::pid_t) -> Option<i32> {
    let mut status = 0;
    // SAFETY: bare et systemkall på eget barn.
    match unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) } {
        0 => None,
        p if p == pid => Some(if libc::WIFEXITED(status) { libc::WEXITSTATUS(status) } else { 1 }),
        _ if std::io::Error::last_os_error().kind() == ErrorKind::Interrupted => None,
        _ => Some(1),
    }
}

fn forelder(mut linje: UnixStream, tjener: libc::pid_t) -> ! {
    // SAFETY: setter bare en behandler som skriver til en atomisk verdi.
    // Uten SA_RESTART, så lesingen under avbrytes av signalet.
    unsafe {
        let mut s: libc::sigaction = std::mem::zeroed();
        s.sa_sigaction = paa_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
        libc::sigaction(libc::SIGTERM, &s, std::ptr::null_mut());
        libc::sigaction(libc::SIGINT, &s, std::ptr::null_mut());
    }
    let mut f = Forelder { okter: HashMap::new(), tjener_gid: miljo("KJOR_SOM_GID", "10001").parse().unwrap_or(10001) };
    let _ = linje.set_read_timeout(Some(Duration::from_millis(500)));
    let mut lest = Vec::new();
    let mut bit = vec![0u8; 64 * 1024];
    let mut stoppes: Option<Instant> = None;
    loop {
        if let Some(kode) = tjener_ferdig(tjener) {
            for uid in f.okter.keys().copied().collect::<Vec<_>>() {
                f.stopp(uid);
            }
            std::process::exit(if stoppes.is_some() { 0 } else { kode });
        }
        if STOPP.load(Ordering::Relaxed) {
            let siden = *stoppes.get_or_insert_with(|| {
                // SAFETY: signal til eget barn.
                unsafe { libc::kill(tjener, libc::SIGTERM) };
                Instant::now()
            });
            if siden.elapsed() > Duration::from_secs(5) {
                // SAFETY: som over.
                unsafe { libc::kill(tjener, libc::SIGKILL) };
            }
        }
        match linje.read(&mut bit) {
            // Tjeneren er borte. Koden hentes i neste runde.
            Ok(0) => std::thread::sleep(Duration::from_millis(100)),
            Ok(n) => lest.extend_from_slice(&bit[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
        while let Some(i) = lest.iter().position(|b| *b == b'\n') {
            let en: Vec<u8> = lest.drain(..=i).collect();
            let svar = if stoppes.is_some() { json!({ "ok": false, "feil": "drengen stoppes" }) } else { f.utfor(&en[..i]) };
            let _ = linje.write_all(format!("{svar}\n").as_bytes());
        }
        if lest.len() > MAKS_BESTILLING {
            eprintln!("Forelder: en bestilling var for stor og er kastet.");
            lest.clear();
        }
    }
}

/// Deler programmet i to. Returnerer bare i barnet, som blir tjeneren,
/// med linjen til forelderen. `None` når øktene ikke kan startes trygt:
/// da virker alt annet, og samtalen er av.
pub fn del_i_to() -> Option<UnixStream> {
    // SAFETY: kalles før det finnes andre tråder.
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("Forelder: tjeneren startet ikke som root, så samtalen med hugren er av.");
        return None;
    }
    let port = miljo("PORT", "8520").parse().unwrap_or(8520);
    if let Err(e) = steng_nettet(port) {
        eprintln!("Forelder: nettet kunne ikke stenges for øktene ({e:#}), så samtalen med hugren er av.");
        return None;
    }
    let (min, din) = match UnixStream::pair() {
        Ok(par) => par,
        Err(e) => {
            eprintln!("Forelder: {e}. Samtalen med hugren er av.");
            return None;
        }
    };
    // SAFETY: programmet har fortsatt én tråd.
    match unsafe { libc::fork() } {
        0 => {
            drop(min);
            Some(din)
        }
        pid if pid > 0 => {
            drop(din);
            forelder(min, pid)
        }
        _ => {
            eprintln!("Forelder: programmet kunne ikke dele seg. Samtalen med hugren er av.");
            None
        }
    }
}

fn kopier(fra: &Path, til: &Path) -> anyhow::Result<()> {
    if til.exists() {
        std::fs::remove_dir_all(til)?;
    }
    if !fra.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(til)?;
    for fil in std::fs::read_dir(fra)?.flatten() {
        if fil.file_type()?.is_file() {
            std::fs::write(til.join(fil.file_name()), std::fs::read(fil.path())?)?;
        }
    }
    Ok(())
}

fn bli_code_server(kjor: &Path, hjem: &Path) -> anyhow::Result<()> {
    // SAFETY: bare systemkall, og programmet har én tråd.
    unsafe {
        ensure!(gyldig_uid(libc::getuid()) && libc::geteuid() == libc::getuid(), "økten må kjøre som en øktbruker");
        // Mappene stenger. Tjeneren leser filene som «andre».
        libc::umask(0o022);
        let tak = libc::rlimit { rlim_cur: MAKS_PROSESSER, rlim_max: MAKS_PROSESSER };
        ensure!(libc::setrlimit(libc::RLIMIT_NPROC, &tak) == 0, "taket på prosesser");
        ensure!(libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0, "no_new_privs");
    }
    let mut inn = Vec::new();
    std::io::stdin().read_to_end(&mut inn)?;
    let o: Oppsett = serde_json::from_slice(&inn)?;
    for (fra, til) in &o.mapper {
        kopier(fra, til).with_context(|| til.display().to_string())?;
    }
    for (sti, innhold) in &o.filer {
        std::fs::create_dir_all(sti.parent().context("sti")?)?;
        std::fs::write(sti, innhold).with_context(|| sti.display().to_string())?;
    }
    let tom = hjem.join("tom");
    std::fs::create_dir_all(&tom)?;
    let logg = std::fs::File::create(kjor.join("logg.txt"))?;
    let feil = Command::new("code-server")
        .arg("--socket")
        .arg(kjor.join("cs.sock"))
        .args(["--socket-mode", "666", "--auth", "none", "--disable-telemetry", "--disable-update-check", "--disable-file-downloads", "--disable-file-uploads"])
        .arg("--user-data-dir")
        .arg(hjem.join("data"))
        .arg("--extensions-dir")
        .arg(miljo("UTVIDELSER", "/opt/utvidelser"))
        .arg(&tom)
        .stdin(Stdio::null())
        .stdout(logg.try_clone()?)
        .stderr(logg)
        .exec();
    Err(feil).context("code-server")
}

/// `cadifai-solidcraft okt <kjør> <hjem>`: startet av forelderen, alt som
/// kontakten. Skriver filene til økten og blir til code-server.
pub fn okt(mut arg: impl Iterator<Item = String>) -> ! {
    let feil = match (arg.next(), arg.next()) {
        (Some(kjor), Some(hjem)) => bli_code_server(Path::new(&kjor), Path::new(&hjem)).err(),
        _ => Some(anyhow::anyhow!("mangler mappene")),
    };
    eprintln!("Økt: {:#}", feil.unwrap_or_else(|| anyhow::anyhow!("ukjent feil")));
    std::process::exit(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kontakten_kan_ikke_bli_en_sti() {
        assert!(gyldig_kontakt("12") && gyldig_kontakt("a-b_C9"));
        for k in ["", ".", "..", "a/b", "../1", "a b", "å", "a\0"] {
            assert!(!gyldig_kontakt(k), "{k:?}");
        }
        assert!(!gyldig_kontakt(&"a".repeat(65)));
    }

    #[test]
    fn bare_oktbrukere_kan_startes_og_stoppes() {
        let mut f = Forelder { okter: HashMap::new(), tjener_gid: 1000 };
        for uid in [0, 1000, 19999, 30000] {
            assert!(f.start(uid, 1, "12", &Oppsett::default()).is_err());
            let linje = serde_json::to_vec(&Bestilling::Stopp { uid }).unwrap();
            assert_eq!(f.utfor(&linje)["ok"], false);
        }
        assert!(f.start(20001, 0, "12", &Oppsett::default()).is_err());
        assert!(f.start(20001, 1, "../2", &Oppsett::default()).is_err());
        assert_eq!(f.utfor(b"tull")["ok"], false);
    }

    #[test]
    fn nettet_aapnes_bare_mot_tjeneren() {
        let r = nettregler(8520);
        let aapne: Vec<&str> = r.lines().filter(|l| l.contains("meta skuid") && l.contains("accept")).collect();
        assert_eq!(aapne.len(), 1);
        assert!(aapne[0].contains("127.0.0.1") && aapne[0].contains("dport 8520"));
        assert!(r.find("accept\n    meta skuid 20000-29999 reject").is_some());
    }
}
