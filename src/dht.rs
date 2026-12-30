//! Minimal BitTorrent DHT client for signed mutable records (BEP 44/46).
use crate::{R, events::{hex, sign, unhex, verify}};
use sha1::{Digest, Sha1};
use std::{env, net::{SocketAddr, ToSocketAddrs, UdpSocket}, time::Duration};

fn b(x: &[u8]) -> Vec<u8> { [format!("{}:", x.len()).as_bytes(), x].concat() }
fn int(n: u64) -> Vec<u8> { format!("i{n}e").into_bytes() }
fn dict(kv: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut o = b"d".to_vec();
    for (k, v) in kv { o.extend(b(k.as_bytes())); o.extend(v); }
    o.push(b'e');
    o
}
/// Raw bytes of the value for `key` in a bencoded dictionary (strings are unwrapped).
fn get<'a>(d: &'a [u8], key: &str) -> Option<&'a [u8]> {
    let mut i = 1;
    if d.first() != Some(&b'd') { return None; }
    while *d.get(i)? != b'e' {
        let (k, n) = item(d, i, 0)?;
        let (v, m) = item(d, n, 0)?;
        if k == key.as_bytes() { return Some(v); }
        i = m;
    }
    None
}
fn item(d: &[u8], i: usize, depth: u8) -> Option<(&[u8], usize)> {
    if depth > 8 { return None; }
    match *d.get(i)? {
        b'i' => { let e = i + d[i..].iter().position(|&c| c == b'e')?; Some((&d[i + 1..e], e + 1)) }
        b'l' | b'd' => {
            let mut j = i + 1;
            while *d.get(j)? != b'e' { j = item(d, j, depth + 1)?.1; }
            Some((&d[i..=j], j + 1))
        }
        _ => {
            let c = i + d[i..].iter().position(|&c| c == b':')?;
            let n: usize = std::str::from_utf8(&d[i..c]).ok()?.parse().ok()?;
            let end = (c + 1).checked_add(n)?;
            Some((d.get(c + 1..end)?, end))
        }
    }
}
#[derive(Clone)]
pub struct Record { pub seq: u64, pub ih: String, pub sig: String }
fn value(ih: &str) -> Vec<u8> { dict(&[("ih", b(&unhex(ih).unwrap_or_default()))]) }
fn signed(salt: &str, seq: u64, ih: &str) -> Vec<u8> {
    [b("salt".as_bytes()), b(salt.as_bytes()), b(b"seq"), int(seq), b(b"v"), value(ih)].concat()
}
pub fn record(salt: &str, seq: u64, ih: &str) -> R<Record> {
    Ok(Record { seq, ih: ih.into(), sig: sign(&signed(salt, seq, ih))? })
}
/// Looks up (pk, salt). If `put` is given, also stores it on the closest nodes.
pub fn lookup(pk: &str, salt: &str, put: Option<&Record>) -> R<Option<Record>> {
    let key = unhex(pk).ok_or("bad public key")?;
    let target = Sha1::digest([&key[..], salt.as_bytes()].concat()).to_vec();
    let mut id = [0u8; 20];
    getrandom::getrandom(&mut id).map_err(|e| e.to_string())?;
    let sock = UdpSocket::bind("0.0.0.0:0")?;
    sock.set_read_timeout(Some(Duration::from_millis(1500)))?;
    let boot = env::var("GITTOR_DHT").unwrap_or("router.bittorrent.com:6881,dht.transmissionbt.com:6881,router.utorrent.com:6881".into());
    // (distance to target, address); bootstrap nodes go first
    let mut todo: Vec<(Vec<u8>, SocketAddr)> = boot.split(',').filter_map(|h| h.to_socket_addrs().ok()?.find(|a| a.is_ipv4())).map(|a| (vec![], a)).collect();
    let (mut seen, mut tokens, mut best) = (Vec::new(), Vec::new(), None::<Record>);
    let mut buf = [0u8; 4096];
    while seen.len() < 96 {
        todo.sort();
        let batch: Vec<_> = todo.drain(..todo.len().min(8)).filter(|x| !seen.contains(&x.1)).collect();
        if batch.is_empty() { if todo.is_empty() { break; } continue; }
        for (_, a) in &batch {
            seen.push(*a);
            let args = dict(&[("id", b(&id)), ("target", b(&target))]);
            let _ = sock.send_to(&dict(&[("a", args), ("q", b(b"get")), ("t", b(b"gt")), ("y", b(b"q"))]), a);
        }
        for _ in 0..batch.len() {
            let Ok((n, from)) = sock.recv_from(&mut buf) else { break };
            let Some(r) = get(&buf[..n], "r") else { continue };
            for c in get(r, "nodes").unwrap_or_default().chunks_exact(26) {
                let dist = c[..20].iter().zip(&target).map(|(x, y)| x ^ y).collect();
                let a = SocketAddr::from(([c[20], c[21], c[22], c[23]], u16::from_be_bytes([c[24], c[25]])));
                todo.push((dist, a));
            }
            if let (Some(t), Some(node)) = (get(r, "token"), get(r, "id")) {
                let dist: Vec<u8> = node.iter().zip(&target).map(|(x, y)| x ^ y).collect();
                tokens.push((dist, from, t.to_vec()));
            }
            let found = || -> Option<Record> {
                let seq = std::str::from_utf8(get(r, "seq")?).ok()?.parse().ok()?;
                let ih = hex(get(get(r, "v")?, "ih")?);
                let sig = hex(get(r, "sig")?);
                (ih.len() == 40 && verify(pk, &signed(salt, seq, &ih), &sig)).then_some(Record { seq, ih, sig })
            };
            if let Some(f) = found() { if best.as_ref().map_or(true, |x| f.seq > x.seq) { best = Some(f); } }
        }
    }
    if let Some(p) = put {
        tokens.sort();
        let mut stored = 0;
        for (_, a, t) in tokens.iter().take(8) {
            let args = dict(&[("id", b(&id)), ("k", b(&key)), ("salt", b(salt.as_bytes())), ("seq", int(p.seq)),
                ("sig", b(&unhex(&p.sig).ok_or("sig")?)), ("token", b(t)), ("v", value(&p.ih))]);
            sock.send_to(&dict(&[("a", args), ("q", b(b"put")), ("t", b(b"pt")), ("y", b(b"q"))]), a)?;
            if let Ok(n) = sock.recv(&mut buf) { if get(&buf[..n], "r").is_some() { stored += 1; } }
        }
        if stored == 0 { return Err("no DHT node stored the record (is UDP blocked?)".into()); }
    }
    Ok(best)
}
