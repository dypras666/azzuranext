//! Gzip dengan zlib-rs, tanpa pustaka C.
use flate2::{Compression, bufread::GzDecoder, write::GzEncoder};
use std::io::{Read, Write};

pub fn gzip(isi: &[u8], tingkat: u32) -> Vec<u8> {
    let mut g = GzEncoder::new(Vec::with_capacity(isi.len() / 4 + 64), Compression::new(tingkat));
    // menulis ke Vec tidak bisa gagal
    let _ = g.write_all(isi);
    g.finish().unwrap_or_default()
}
/// Hasilnya dibatasi supaya simpanan yang rusak tidak memakan RAM.
pub fn gunzip(isi: &[u8], batas: u64) -> Option<Vec<u8>> {
    let mut h = Vec::with_capacity(isi.len() * 5);
    GzDecoder::new(isi).take(batas + 1).read_to_end(&mut h).ok()?;
    (h.len() as u64 <= batas).then_some(h)
}
/// Jenis isi yang mengecil kalau dipadatkan.
pub fn layak(jenis: &str) -> bool {
    let j = jenis.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    j.starts_with("text/") || matches!(j.as_str(), "application/javascript" | "application/json" | "application/manifest+json" | "application/xml" | "application/rss+xml" | "application/atom+xml" | "application/ld+json" | "application/xhtml+xml" | "application/wasm" | "image/svg+xml" | "image/x-icon" | "font/ttf" | "font/otf")
}

#[cfg(test)]
mod uji {
    use super::*;
    #[test]
    fn bolak_balik() {
        let a = "halo dunia ".repeat(5000);
        let g = gzip(a.as_bytes(), 6);
        assert!(g.len() < a.len() / 20);
        assert_eq!(gunzip(&g, 1 << 20).unwrap(), a.as_bytes());
        assert_eq!(gunzip(&g, 100), None);
        assert_eq!(gunzip(b"bukan gzip", 100), None);
    }
    #[test]
    fn jenis() {
        assert!(layak("text/html; charset=utf-8") && layak("text/x-component") && layak("image/svg+xml"));
        assert!(!layak("image/webp") && !layak("font/woff2") && !layak(""));
    }
}
