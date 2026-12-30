mod dht;
mod events;
mod web;
use sha1::{Digest, Sha1};
use std::{env, fs, path::{Path, PathBuf}, process::Command, thread, time::{Duration, SystemTime, UNIX_EPOCH}};
pub type R<T> = Result<T, Box<dyn std::error::Error>>;

fn run(cmd: &str, args: &[&str]) -> R<()> {
    let ok = Command::new(cmd).args(args).status().map_err(|e| format!("{cmd}: {e}"))?.success();
    if ok { Ok(()) } else { Err(format!("{cmd} failed").into()) }
}
fn sevenz() -> &'static str {
    for c in ["7z", "7zz", r"C:\Program Files\7-Zip\7z.exe"] {
        if Command::new(c).output().is_ok() { return c; }
    }
    "7z"
}
pub fn s(p: &Path) -> &str { p.to_str().expect("path must be UTF-8") }
pub fn trackers(repo: &Path) -> Vec<String> {
    fs::read_to_string(repo.join(".git/gittor-trackers")).unwrap_or_default()
        .lines().map(String::from).collect()
}
fn enc(x: &str) -> String {
    x.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
fn bstr(out: &mut Vec<u8>, v: &[u8]) {
    out.extend(format!("{}:", v.len()).bytes());
    out.extend(v);
}

/// Writes a .torrent for root/<version>/snapshot.7z and returns its info hash.
fn torrent(root: &Path, out: &Path, tr: &[String]) -> R<String> {
    const PIECE: usize = 262_144;
    let mut vers: Vec<String> = fs::read_dir(root)?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    vers.sort();
    let (mut data, mut list, mut pieces) = (Vec::new(), b"l".to_vec(), Vec::new());
    for v in &vers {
        let f = fs::read(root.join(v).join("snapshot.7z"))?;
        list.extend(format!("d6:lengthi{}e4:pathl", f.len()).bytes());
        bstr(&mut list, v.as_bytes());
        bstr(&mut list, b"snapshot.7z");
        list.extend(b"ee");
        data.extend(f);
        while data.len() >= PIECE { pieces.extend(Sha1::digest(&data[..PIECE])); data.drain(..PIECE); }
    }
    if !data.is_empty() { pieces.extend(Sha1::digest(&data)); }
    list.push(b'e');
    let mut info = b"d5:files".to_vec();
    info.extend(list);
    info.extend(b"4:name");
    bstr(&mut info, root.file_name().ok_or("name")?.to_string_lossy().as_bytes());
    info.extend(format!("12:piece lengthi{PIECE}e6:pieces").bytes());
    bstr(&mut info, &pieces);
    info.push(b'e');
    let mut t = b"d".to_vec();
    if !tr.is_empty() {
        bstr(&mut t, b"announce-list");
        t.push(b'l');
        for u in tr { t.push(b'l'); bstr(&mut t, u.as_bytes()); t.push(b'e'); }
        t.push(b'e');
    }
    bstr(&mut t, b"info");
    t.extend(&info);
    t.push(b'e');
    fs::write(out, t)?;
    Ok(events::hex(&Sha1::digest(&info)))
}

fn salt(key: &str) -> String { events::hex(&Sha1::digest(key.as_bytes()))[..16].into() }
fn param<'a>(link: &'a str, name: &str) -> R<&'a str> {
    link.split(['?', '&']).find_map(|p| p.strip_prefix(name)).ok_or_else(|| format!("link lacks {name}").into())
}
fn save(dir: &Path, r: &dht::Record) -> R<()> { Ok(fs::write(dir.join("record"), format!("{} {} {}", r.seq, r.ih, r.sig))?) }
fn load(dir: &Path) -> Option<dht::Record> {
    let t = fs::read_to_string(dir.join("record")).ok()?;
    let mut p = t.split(' ');
    Some(dht::Record { seq: p.next()?.parse().ok()?, ih: p.next()?.into(), sig: p.next()?.into() })
}

fn publish(repo: &Path) -> R<()> {
    let repo = crate::canon(repo)?;
    let name = format!("{}.gittor", repo.file_name().ok_or("bad repo path")?.to_string_lossy());
    let dir = repo.join(".git/gittor");
    let pk = events::me()?;
    let current = events::git(&repo, &["symbolic-ref", "--short", "HEAD"])?;
    let branch = fs::read_to_string(repo.join(".git/gittor-branch")).unwrap_or_else(|_| current.clone());
    if current != branch { return Err(format!("switch to '{branch}' before publishing (set in .git/gittor-branch)").into()); }
    fs::write(repo.join(".git/gittor-branch"), &branch)?;
    // never mix another publisher's versions into mine
    if fs::read_to_string(dir.join("owner")).unwrap_or_default() != pk { let _ = fs::remove_dir_all(&dir); }
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("owner"), &pk)?;
    if events::host(&repo).is_empty() { fs::write(repo.join(".git/gittor-host"), &pk)?; }
    let key = match fs::read_to_string(repo.join(".git/gittor-key")) {
        Ok(k) => k,
        Err(_) => {
            let mut k = [0u8; 32];
            getrandom::getrandom(&mut k).map_err(|e| e.to_string())?;
            fs::write(repo.join(".git/gittor-key"), events::hex(&k))?;
            events::hex(&k)
        }
    };
    let seq = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs().max(load(&dir).map_or(0, |r| r.seq + 1));
    let root = dir.join("data").join(&name);
    let ver = root.join(format!("{seq:012}"));
    fs::create_dir_all(&ver)?;
    let (bundle, sig) = (ver.join("repo.bundle"), ver.join("repo.sig"));
    run("git", &["-C", s(&repo), "bundle", "create", s(&bundle), "HEAD", &format!("refs/heads/{branch}"), "--tags", "--glob=refs/gittor/*"])?;
    fs::write(&sig, events::sign(&fs::read(&bundle)?)?)?;
    run(sevenz(), &["a", "-mhe=on", &format!("-p{key}"), s(&ver.join("snapshot.7z")), s(&bundle), s(&sig)])?;
    fs::remove_file(bundle)?;
    fs::remove_file(sig)?;
    let tr = trackers(&repo);
    let ih = torrent(&root, &dir.join("share.torrent"), &tr)?;
    let rec = dht::record(&salt(&key), seq, &ih)?;
    save(&dir, &rec)?;
    let tail: String = tr.iter().map(|t| format!("&tr={}", enc(t))).collect();
    let permanent = format!("magnet:?xs=urn:btpk:{pk}&s={}&x.key={key}&dn={}{tail}", salt(&key), enc(&name));
    let snapshot = format!("magnet:?xt=urn:btih:{ih}&x.key={key}&dn={}{tail}", enc(&name));
    fs::write(dir.join("magnet.txt"), format!("Permanent (GITTOR):\n{permanent}\nThis version (any torrent client):\n{snapshot}\n"))?;
    println!("{permanent}\n{snapshot}");
    if let Err(e) = dht::lookup(&pk, &salt(&key), Some(&rec)) { eprintln!("warning: {e}; seeding will retry"); }
    Ok(())
}

/// Seeds the current torrent, restarts after a new publish and refreshes the DHT record.
fn seed(repo: &Path) -> R<()> {
    let dir = repo.join(".git/gittor");
    let t = dir.join("share.torrent");
    loop {
        let stamp = fs::metadata(&t)?.modified()?;
        let origin = fs::read_to_string(repo.join(".git/gittor-origin")).unwrap_or_default();
        let own = fs::read_to_string(repo.join(".git/gittor-key")).ok();
        let who = match (&own, fs::read_to_string(dir.join("owner")).ok()) {
            (Some(k), Some(pk)) => Some((pk, salt(k))),
            _ => param(&origin, "xs=urn:btpk:").ok().zip(param(&origin, "s=").ok()).map(|(a, b)| (a.into(), b.into())),
        };
        let tr = format!("--bt-tracker={}", trackers(repo).join(","));
        let mut child = Command::new("aria2c").args(["-V", "--seed-ratio=0.0", "--enable-peer-exchange=true", &tr, "-d", s(&dir.join("data")), s(&t)]).spawn()?;
        let mut ticks = 0;
        while fs::metadata(&t)?.modified()? == stamp {
            if ticks % 360 == 0 {
                if let (Some((pk, salt)), Some(r)) = (&who, load(&dir)) {
                    if let Err(e) = dht::lookup(pk, salt, Some(&r)) { eprintln!("DHT: {e}"); }
                }
            }
            if child.try_wait()?.is_some() { return Err("aria2c stopped".into()); }
            thread::sleep(Duration::from_secs(5));
            ticks += 1;
        }
        child.kill()?;
        child.wait()?;
    }
}

struct Fetched { dir: PathBuf, record: dht::Record }
/// Resolves a permanent link, downloads all versions and unpacks the newest.
fn fetch(link: &str) -> R<Fetched> {
    let (pk, sl, key) = (param(link, "xs=urn:btpk:")?, param(link, "s=")?, param(link, "x.key=")?);
    let record = dht::lookup(pk, sl, None)?.ok_or("publisher's record not found; is anyone seeding?")?;
    let mut n = [0u8; 16];
    getrandom::getrandom(&mut n).map_err(|e| e.to_string())?;
    let dir = env::temp_dir().join(format!("gittor-{}", events::hex(&n)));
    fs::create_dir(&dir)?;
    #[cfg(unix)]
    fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    fs::create_dir_all(dir.join("data"))?;
    let mut m = format!("magnet:?xt=urn:btih:{}", record.ih);
    for t in link.split('&').filter(|p| p.starts_with("tr=")) { m = m + "&" + t; }
    run("aria2c", &["--seed-time=0", "--bt-save-metadata=true", "-d", s(&dir.join("data")), &m])?;
    let root = fs::read_dir(dir.join("data"))?.flatten().map(|e| e.path()).find(|p| p.is_dir()).ok_or("empty download")?;
    let newest = fs::read_dir(root)?.flatten().map(|e| e.path()).max().ok_or("no versions")?;
    run(sevenz(), &["e", &format!("-p{key}"), &format!("-o{}", s(&dir)), s(&newest.join("snapshot.7z"))])?;
    if !events::verify(pk, &fs::read(dir.join("repo.bundle"))?, &fs::read_to_string(dir.join("repo.sig"))?) {
        return Err("bad signature: not from the publisher named in the link".into());
    }
    Ok(Fetched { dir, record })
}
fn copy(from: &Path, to: &Path) -> R<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(from)?.flatten() { copy(&e.path(), &to.join(e.file_name()))?; }
    } else { fs::copy(from, to)?; }
    Ok(())
}
/// Keeps the download so this clone can seed it.
fn keep(f: &Fetched, repo: &Path) -> R<()> {
    let to = repo.join(".git/gittor");
    copy(&f.dir.join("data"), &to.join("data"))?;
    fs::copy(to.join("data").join(format!("{}.torrent", f.record.ih)), to.join("share.torrent"))?;
    save(&to, &f.record)?;
    let _ = fs::remove_file(to.join("owner"));
    Ok(fs::remove_dir_all(&f.dir)?)
}
fn maybe_seed(repo: &str) -> R<()> {
    if env::var_os("GITTOR_NOSEED").is_some() { Ok(()) } else { seed(Path::new(repo)) }
}

fn main() -> R<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["publish", repo] => publish(Path::new(repo)),
        ["seed", repo] => seed(Path::new(repo)),
        ["clone", link, dest] => {
            let f = fetch(link)?;
            let (d, bundle) = (Path::new(dest), f.dir.join("repo.bundle"));
            run("git", &["clone", s(&bundle), dest])?;
            events::import(d, &bundle)?;
            fs::write(d.join(".git/gittor-host"), param(link, "xs=urn:btpk:")?)?;
            fs::write(d.join(".git/gittor-origin"), link)?;
            let tr: Vec<String> = link.split('&').filter_map(|p| p.strip_prefix("tr=")).map(web::dec).collect();
            fs::write(d.join(".git/gittor-trackers"), tr.join("\n"))?;
            fs::write(d.join(".git/gittor-branch"), events::git(d, &["symbolic-ref", "--short", "HEAD"])?)?;
            keep(&f, d)?;
            maybe_seed(dest)
        }
        ["pull", repo] => {
            let d = Path::new(repo);
            let branch = fs::read_to_string(d.join(".git/gittor-branch"))?;
            if events::git(d, &["symbolic-ref", "--short", "HEAD"])? != branch { return Err(format!("switch to '{branch}' before pulling").into()); }
            let f = fetch(&fs::read_to_string(d.join(".git/gittor-origin"))?)?;
            if load(&d.join(".git/gittor")).is_some_and(|r| f.record.seq < r.seq) { return Err("the link points to an older version; refusing".into()); }
            let bundle = f.dir.join("repo.bundle");
            run("git", &["-C", repo, "pull", "--ff-only", s(&bundle), &branch])?;
            events::import(d, &bundle)?;
            keep(&f, d)?;
            maybe_seed(repo)
        }
        ["sync", link, repo] => {
            let f = fetch(link)?;
            events::import(Path::new(repo), &f.dir.join("repo.bundle"))?;
            println!("Issues and PRs updated");
            Ok(fs::remove_dir_all(f.dir)?)
        }
        ["web", repo] => web::serve(Path::new(repo)),
        ["tracker", op, repo, rest @ ..] => {
            let repo = Path::new(repo);
            let mut t = trackers(repo);
            match (*op, rest) {
                ("list", []) => {}
                ("add", [u]) => t.push(u.to_string()),
                ("remove", [u]) => t.retain(|x| x != u),
                ("edit", [old, new]) => t.iter_mut().filter(|x| *x == old).for_each(|x| *x = new.to_string()),
                _ => return Err("tracker list|add|remove|edit <repo> [url] [new-url]".into()),
            }
            fs::write(repo.join(".git/gittor-trackers"), t.join("\n"))?;
            t.iter().for_each(|x| println!("{x}"));
            Ok(())
        }
        _ => Err("usage: gittor web <repo> | sync <magnet> <repo> | publish <repo> | seed <repo> | clone <link> <dir> | pull <repo> | tracker ...".into()),
    }
}

pub fn canon(p: &Path) -> R<PathBuf> {
    let c = fs::canonicalize(p)?;
    let t = s(&c);
    Ok(t.strip_prefix(r"\\?\").filter(|x| x.as_bytes().get(1) == Some(&b':')).map(PathBuf::from).unwrap_or(c.clone()))
}
