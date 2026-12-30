//! Issues, PRs, comments, approvals and hides: signed commits under refs/gittor/.
use crate::{R, s};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use std::{env, fs, path::{Path, PathBuf}, process::Command, time::{SystemTime, UNIX_EPOCH}};

pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
pub fn unhex(x: &str) -> Option<Vec<u8>> {
    (0..x.len()).step_by(2).map(|i| u8::from_str_radix(x.get(i..i + 2)?, 16).ok()).collect()
}
fn key() -> R<SigningKey> {
    let home = env::var("GITTOR_HOME").or_else(|_| env::var("HOME").map(|h| h + "/.gittor"))
        .or_else(|_| env::var("USERPROFILE").map(|h| h + "/.gittor"))?;
    let p = PathBuf::from(home).join("key");
    if !p.exists() {
        fs::create_dir_all(p.parent().ok_or("home")?)?;
        let mut k = [0u8; 32];
        getrandom::getrandom(&mut k).map_err(|e| e.to_string())?;
        fs::write(&p, k)?;
        #[cfg(unix)]
        fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    }
    Ok(SigningKey::from_bytes(&fs::read(p)?.try_into().map_err(|_| "bad key file")?))
}
pub fn me() -> R<String> { Ok(hex(key()?.verifying_key().as_bytes())) }
pub fn sign(data: &[u8]) -> R<String> { Ok(hex(&key()?.sign(data).to_bytes())) }
pub fn verify(pk: &str, data: &[u8], sig: &str) -> bool {
    let check = || -> Option<bool> {
        let k = VerifyingKey::from_bytes(&unhex(pk)?.try_into().ok()?).ok()?;
        let g = Signature::from_slice(&unhex(sig)?).ok()?;
        Some(k.verify_strict(data, &g).is_ok())
    };
    check() == Some(true)
}
pub fn git(repo: &Path, args: &[&str]) -> R<String> {
    let o = Command::new("git").arg("-C").arg(repo).args(args)
        .env("GIT_COMMITTER_NAME", "gittor").env("GIT_COMMITTER_EMAIL", "g@gittor")
        .env("GIT_AUTHOR_NAME", "gittor").env("GIT_AUTHOR_EMAIL", "g@gittor").output()?;
    if !o.status.success() { return Err(String::from_utf8_lossy(&o.stderr).into_owned().into()); }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}
pub fn host(repo: &Path) -> String { fs::read_to_string(repo.join(".git/gittor-host")).unwrap_or_default() }

pub fn is_oid(x: &str) -> bool { matches!(x.len(), 40 | 64) && x.bytes().all(|b| b.is_ascii_hexdigit()) }
/// Identifies a repository by its first commit, so approvals cannot be replayed elsewhere.
pub fn repo_id(repo: &Path) -> String {
    git(repo, &["rev-list", "--max-parents=0", "HEAD"]).unwrap_or_default().lines().last().unwrap_or_default().into()
}

pub struct Event { pub id: String, pub by: String, pub kind: String, pub target: String, pub head: String, pub title: String, pub body: String }

pub fn add(repo: &Path, kind: &str, target: &str, head: &str, title: &str, body: &str) -> R<()> {
    let head = if head.is_empty() { String::new() } else { git(repo, &["rev-parse", "--verify", &format!("{head}^{{commit}}")])? };
    let id = format!("{}", SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos());
    let one = |x: &str| x.replace(['\r', '\n'], " ");
    let text = format!("{id}\n{kind}\n{}\n{head}\n{}\n{}", one(target), one(title), body.replace('\r', "").trim());
    let msg = format!("{} {}\n{text}", me()?, sign(text.as_bytes())?);
    let tree = git(repo, &["mktree"])?; // no stdin: empty tree
    let mut a = vec!["commit-tree", &tree, "-m", &msg];
    if !head.is_empty() { a.extend(["-p", &head]); }
    let c = git(repo, &a)?;
    git(repo, &["update-ref", &format!("refs/gittor/{}/{id}", me()?), &c])?;
    Ok(())
}
/// Events with valid signatures, oldest first.
pub fn all(repo: &Path) -> Vec<Event> {
    let raw = git(repo, &["for-each-ref", "--format=%(contents)%00", "refs/gittor"]).unwrap_or_default();
    let mut v: Vec<Event> = raw.split('\0').filter_map(|m| {
        let (first, text) = m.trim_start().split_once('\n')?;
        let (by, sig) = first.split_once(' ')?;
        let text = text.trim_end();
        // git strips trailing blank lines, so an empty body loses its newline
        if !verify(by, text.as_bytes(), sig) && !verify(by, format!("{text}\n").as_bytes(), sig) { return None; }
        let mut p = text.splitn(6, '\n').map(String::from);
        Some(Event { id: p.next()?, kind: p.next()?, target: p.next()?, head: p.next()?, title: p.next()?, body: p.next().unwrap_or_default(), by: by.into() })
    }).filter(|e| (e.head.is_empty() || is_oid(&e.head)) && !e.id.is_empty() && e.id.bytes().all(|b| b.is_ascii_digit())).collect();
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v
}
/// Copies events (and PR commits) from a bundle without touching branches.
pub fn import(repo: &Path, bundle: &Path) -> R<()> {
    git(repo, &["fetch", s(bundle), "refs/gittor/*:refs/gittor/*"])?;
    Ok(())
}
