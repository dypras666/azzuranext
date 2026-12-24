//! Berkas statis: `/_next/static/` dan folder `public/`. Daftarnya dibaca sekali saat mulai, sama seperti Next.js.
use crate::{atur::Atur, badan::Badan};
use bytes::Bytes;
use std::{collections::HashMap, fs, io::{Read, Seek, SeekFrom}, path::{Path, PathBuf}, time::UNIX_EPOCH};
use tokio::sync::mpsc;

pub struct Berkas { pub besar: u64, pub ubah: u64, pub abadi: bool }

pub fn kumpul(a: &Atur) -> HashMap<String, Berkas> {
    let mut h = HashMap::new();
    telusuri(&a.akar.join("public"), &a.basis, false, &mut h);
    telusuri(&a.dist.join("static"), &format!("{}/_next/static", a.basis), true, &mut h);
    h
}
fn telusuri(dir: &Path, awalan: &str, abadi: bool, h: &mut HashMap<String, Berkas>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (Ok(nama), Ok(m)) = (e.file_name().into_string(), fs::metadata(e.path())) else { continue };
        let jalur = format!("{awalan}/{nama}");
        if m.is_dir() { telusuri(&e.path(), &jalur, abadi, h); }
        else { h.insert(jalur, Berkas { besar: m.len(), abadi, ubah: m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64) }); }
    }
}
/// Hanya dipanggil untuk jalur yang ada di daftar, jadi tidak bisa keluar dari folder.
pub fn letak(a: &Atur, jalur: &str, abadi: bool) -> PathBuf {
    let j = jalur.strip_prefix(a.basis.as_str()).unwrap_or(jalur);
    if abadi { a.dist.join("static").join(j.trim_start_matches("/_next/static/")) } else { a.akar.join("public").join(j.trim_start_matches('/')) }
}
pub fn jenis(jalur: &str) -> &'static str {
    match jalur.rsplit('/').next().unwrap_or("").rsplit_once('.').map_or("", |x| x.1).to_ascii_lowercase().as_str() {
        "js" | "mjs" => "application/javascript; charset=UTF-8", "css" => "text/css; charset=UTF-8", "html" | "htm" => "text/html; charset=UTF-8",
        "json" | "map" => "application/json; charset=UTF-8", "txt" => "text/plain; charset=UTF-8", "xml" => "application/xml", "webmanifest" => "application/manifest+json; charset=UTF-8",
        "svg" => "image/svg+xml", "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "gif" => "image/gif", "webp" => "image/webp", "avif" => "image/avif", "ico" => "image/x-icon", "bmp" => "image/bmp",
        "woff" => "font/woff", "woff2" => "font/woff2", "ttf" => "font/ttf", "otf" => "font/otf", "eot" => "application/vnd.ms-fontobject",
        "mp4" => "video/mp4", "webm" => "video/webm", "mp3" => "audio/mpeg", "ogg" => "audio/ogg", "wav" => "audio/wav", "pdf" => "application/pdf", "zip" => "application/zip", "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}
/// Satu rentang `bytes=a-b`. Err berarti rentangnya di luar berkas (416). None berarti kirim utuh.
pub fn rentang(t: Option<&str>, besar: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some((a, b)) = t.and_then(|t| t.strip_prefix("bytes=")).filter(|t| !t.contains(',')).and_then(|t| t.split_once('-')) else { return Ok(None) };
    let (a, b) = (a.trim(), b.trim());
    let (mulai, akhir) = match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(a), Ok(b)) if a <= b => (a, b.min(besar.saturating_sub(1))),
        (Ok(a), Err(_)) if b.is_empty() => (a, besar.saturating_sub(1)),
        (Err(_), Ok(n)) if a.is_empty() && n > 0 => (besar.saturating_sub(n), besar.saturating_sub(1)),
        _ => return Ok(None),
    };
    if mulai >= besar { Err(()) } else { Ok(Some((mulai, akhir))) }
}
/// Membaca berkas bertahap 64 KB, supaya video atau PDF besar tidak dimuat utuh ke RAM.
pub fn alirkan(p: PathBuf, mulai: u64, panjang: u64) -> Badan {
    let (ke, dari) = mpsc::channel(2);
    tokio::task::spawn_blocking(move || {
        let mut sisa = panjang;
        let mut f = match fs::File::open(&p).and_then(|mut f| f.seek(SeekFrom::Start(mulai)).map(|_| f)) { Ok(f) => f, Err(e) => { let _ = ke.blocking_send(Err(e)); return; } };
        while sisa > 0 {
            let mut b = vec![0; sisa.min(65536) as usize];
            match f.read(&mut b) {
                Ok(0) => { let _ = ke.blocking_send(Err(std::io::ErrorKind::UnexpectedEof.into())); return; }
                Ok(n) => { b.truncate(n); sisa -= n as u64; if ke.blocking_send(Ok(Bytes::from(b))).is_err() { return; } }
                Err(e) => { let _ = ke.blocking_send(Err(e)); return; }
            }
        }
    });
    Badan::Saluran { dari, sisa: panjang }
}

#[cfg(test)]
mod uji {
    use super::*;
    #[test]
    fn rentang_berkas() {
        assert_eq!(rentang(None, 100), Ok(None));
        assert_eq!(rentang(Some("bytes=0-9"), 100), Ok(Some((0, 9))));
        assert_eq!(rentang(Some("bytes=90-"), 100), Ok(Some((90, 99))));
        assert_eq!(rentang(Some("bytes=-10"), 100), Ok(Some((90, 99))));
        assert_eq!(rentang(Some("bytes=-500"), 100), Ok(Some((0, 99))));
        assert_eq!(rentang(Some("bytes=50-999"), 100), Ok(Some((50, 99))));
        assert_eq!(rentang(Some("bytes=100-"), 100), Err(()));
        for x in ["bytes=5-1", "bytes=a-b", "bytes=0-1,5-6", "items=0-1", "bytes=-0", "bytes=-"] { assert_eq!(rentang(Some(x), 100), Ok(None), "{x}"); }
    }
    #[test]
    fn jenis_isi() { assert_eq!((jenis("/a/b.JS"), jenis("/x.woff2"), jenis("/tanpa")), ("application/javascript; charset=UTF-8", "font/woff2", "application/octet-stream")); }
}
