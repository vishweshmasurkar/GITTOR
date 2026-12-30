//! Local web UI. Binds to 127.0.0.1 only.
use crate::{R, events::*, trackers};
use std::{collections::HashMap, env, fs, io::{BufRead, BufReader, Read, Write}, net::TcpListener, path::Path, process::Command};

fn esc(x: &str) -> String { x.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
pub fn dec(x: &str) -> String {
    let b = x.as_bytes();
    let (mut o, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let h = if b[i] == b'%' { x.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) } else { None };
        match h { Some(c) => { o.push(c); i += 3 } None => { o.push(if b[i] == b'+' { b' ' } else { b[i] }); i += 1 } }
    }
    String::from_utf8_lossy(&o).into_owned()
}
fn form(token: &str, op: &str, label: &str, fields: &[&str], hidden: &str) -> String {
    let inputs: String = fields.iter().enumerate().map(|(i, f)| format!("<input name=a{i} placeholder=\"{f}\">")).collect();
    format!("<form method=post><input type=hidden name=t value={token}><input type=hidden name=op value={op}><input type=hidden name=id value=\"{}\">{inputs}<button>{label}</button></form>", esc(hidden))
}
fn page(repo: &Path, t: &str, note: &str) -> String {
    let (host, me) = (host(repo), me().unwrap_or_default());
    let is_host = host.is_empty() || host == me;
    let ev = all(repo);
    let rid = repo_id(repo);
    let by_host = |kind: &str, x: &str| ev.iter().any(|e| e.by == host && e.kind == kind && e.target == x && e.title == rid);
    let g = |a: &[&str]| esc(&git(repo, a).unwrap_or_default());
    let mut h = format!("<!doctype html><meta charset=utf-8><title>GITTOR</title><style>:root{{color-scheme:light dark}}body{{font:15px system-ui;max-width:60rem;margin:auto;padding:1rem}}pre{{overflow:auto}}input{{margin:2px}}</style><h1>GITTOR</h1><p>{} | you are {}<pre>{}</pre>", esc(&repo.display().to_string()), if is_host { "the host" } else { "a peer" }, esc(note));
    h += &format!("<h2>Share</h2><pre>{}</pre>", esc(&fs::read_to_string(repo.join(".git/gittor/magnet.txt")).unwrap_or_default()));
    h += &(form(t, "publish", "Publish my version", &[], "") + &form(t, "seed", "Seed", &[], ""));
    h += &form(t, "pull", "Pull official", &[], "");
    h += &form(t, "sync", "Get issues and PRs", &["magnet link"], "");
    h += &form(t, "clone", "Clone", &["magnet link", "new folder"], "");
    h += &form(t, "create", "Create repo", &["new folder"], "");
    h += &format!("<h2>Trackers</h2><pre>{}</pre>", esc(&trackers(repo).join("\n")));
    h += &(form(t, "add", "Add", &["url"], "") + &form(t, "edit", "Edit", &["old url", "new url"], "") + &form(t, "remove", "Remove", &["url"], ""));
    h += &format!("<h2>Code</h2><pre>{}\n\n{}</pre><h2>Issues and PRs</h2>", g(&["ls-tree", "-r", "--name-only", "HEAD"]), g(&["log", "--oneline", "-15"]));
    h += &(form(t, "issue", "New issue", &["title", "text"], "") + &form(t, "pr", "New PR", &["title", "text", "branch"], ""));
    for e in ev.iter().filter(|e| (e.kind == "issue" || e.kind == "pr") && !by_host("hide", &e.id)) {
        let tag = |k: &str| if k == host { "host" } else if by_host("approve", k) { "contributor" } else { "guest" };
        h += &format!("<hr><h3>{}: {}</h3><p>{} {}<p>{}", e.kind, esc(&e.title), &e.by[..8], tag(&e.by), esc(&e.body));
        if e.kind == "pr" {
            let merged = git(repo, &["merge-base", "--is-ancestor", &e.head, "HEAD"]).is_ok();
            h += &format!("<p>{}<pre>{}</pre>", if merged { "Merged" } else { "Open" }, g(&["show", "--stat", "-p", &e.head]));
            if is_host && !merged { h += &form(t, "merge", "Merge", &[], &e.head); }
        }
        for c in ev.iter().filter(|c| c.kind == "comment" && c.target == e.id && !by_host("hide", &c.id)) {
            h += &format!("<blockquote>{} {}: {}</blockquote>", &c.by[..8], tag(&c.by), esc(&c.body));
        }
        h += &form(t, "comment", "Comment", &["text"], &e.id);
        if is_host { h += &(form(t, "approve", "Approve author", &[], &e.by) + &form(t, "hide", "Hide", &[], &e.id)); }
    }
    h
}
fn act(repo: &Path, f: &HashMap<String, String>, seeds: &mut HashMap<std::path::PathBuf, std::process::Child>) -> R<String> {
    let v = |k: &str| f.get(k).map(String::as_str).unwrap_or("");
    let (op, id, a, b, c) = (v("op"), v("id"), v("a0"), v("a1"), v("a2"));
    let r = repo.to_str().ok_or("path")?;
    let me_exe = env::current_exe()?;
    let call = |args: &[&str]| -> R<String> {
        let o = Command::new(&me_exe).args(args).env("GITTOR_NOSEED", "1").output()?;
        Ok(String::from_utf8_lossy(&[o.stdout, o.stderr].concat()).into_owned())
    };
    let mut seed = |p: &str| -> R<()> {
        let p = crate::canon(Path::new(p))?;
        if let Some(c) = seeds.get_mut(&p) { if c.try_wait()?.is_none() { return Ok(()); } }
        let c = Command::new(&me_exe).arg("seed").arg(&p).spawn()?;
        seeds.insert(p, c);
        Ok(())
    };
    let host_only = || -> R<()> { if host(repo) == me()? { Ok(()) } else { Err("only the host can do that (publish first)".into()) } };
    Ok(match op {
        "publish" => call(&["publish", r])?,
        "seed" => { seed(r)?; "Seeding".into() }
        "pull" => call(&["pull", r])?,
        "sync" => call(&["sync", a, r])?,
        "clone" => { let out = call(&["clone", a, b])?; if Path::new(b).join(".git/gittor/share.torrent").exists() { seed(b)?; } out }
        "create" => { git(repo, &["init", a])?; format!("Created. Open it with: gittor web {a}") }
        "add" | "remove" => call(&["tracker", op, r, a])?,
        "edit" => call(&["tracker", op, r, a, b])?,
        "issue" => { add(repo, op, "", "", a, b)?; "Saved. Publish to share it.".into() }
        "pr" => { if c.is_empty() { return Err("a PR needs a branch".into()); } add(repo, op, "", c, a, b)?; "Saved. Publish and send your link to the host.".into() }
        "comment" => { add(repo, op, id, "", "", a)?; "Saved".into() }
        "approve" | "hide" => { host_only()?; add(repo, op, id, "", &repo_id(repo), "")?; "Saved".into() }
        "merge" => {
            host_only()?;
            if !all(repo).iter().any(|e| e.kind == "pr" && e.head == id && is_oid(id)) { return Err("unknown PR".into()); }
            if let Err(e) = git(repo, &["merge", "--no-ff", "-m", "Merge PR", id]) {
                let _ = git(repo, &["merge", "--abort"]);
                return Err(format!("merge failed and was undone; resolve it in a terminal. {e}").into());
            } "Merged. Publish to sign it.".into() }
        _ => return Err("unknown action".into()),
    })
}
pub fn serve(repo: &Path) -> R<()> {
    let repo = crate::canon(repo)?;
    let mut k = [0u8; 16];
    getrandom::getrandom(&mut k).map_err(|e| e.to_string())?;
    let token = hex(&k);
    let l = TcpListener::bind("127.0.0.1:7878")?;
    println!("Open http://127.0.0.1:7878");
    let mut seeds = HashMap::new();
    for stream in l.incoming() {
        let one = || -> R<()> {
            let mut st = stream?;
            st.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
            let mut r = BufReader::new(st.try_clone()?);
            let (mut first, mut len, mut ok_host) = (String::new(), 0usize, false);
            r.read_line(&mut first)?;
            loop {
                let mut line = String::new();
                if r.read_line(&mut line)? == 0 || line == "\r\n" { break; }
                let line = line.to_ascii_lowercase();
                if let Some(x) = line.strip_prefix("content-length:") { len = x.trim().parse()?; }
                if let Some(x) = line.strip_prefix("host:") { ok_host = ["127.0.0.1:7878", "localhost:7878"].contains(&x.trim()); }
            }
            if !ok_host || len > 100_000 { return Ok(()); } // blocks DNS rebinding
            let mut note = String::new();
            if first.starts_with("POST") {
                let mut body = vec![0; len];
                r.read_exact(&mut body)?;
                let f: HashMap<_, _> = String::from_utf8_lossy(&body).split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (dec(k), dec(v))).collect();
                if f.get("t") != Some(&token) { return Ok(()); }
                note = act(&repo, &f, &mut seeds).unwrap_or_else(|e| e.to_string());
            }
            let h = page(&repo, &token, &note);
            write!(st, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{h}", h.len())?;
            Ok(())
        };
        if let Err(e) = one() { eprintln!("{e}"); }
    }
    Ok(())
}
