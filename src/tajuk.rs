//! Pengolahan tajuk HTTP: aturan cache, negosiasi gzip, dan penyaringan tajuk antar-hop.
use hyper::{HeaderMap, header::{self, HeaderName, HeaderValue}};

pub const SETAHUN: u32 = 31536000;
/// Ditulis masuk.cjs: ada permintaan ke server data yang gagal selagi halaman ini disusun, jadi isinya mungkin tidak lengkap.
pub const RAGU: HeaderName = HeaderName::from_static("x-azn-ragu");

#[derive(Debug, PartialEq, Default)]
pub struct Aturan { pub segar: Option<u32>, pub basi: u32, pub larang: bool }

/// Membaca Cache-Control dari sudut pandang simpanan bersama.
pub fn aturan(t: &HeaderMap) -> Aturan {
    let (mut a, mut umum) = (Aturan::default(), None);
    for v in t.get_all(header::CACHE_CONTROL).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')) {
        let (n, isi) = match v.trim().split_once('=') { Some((n, i)) => (n.trim(), i.trim().trim_matches('"').parse::<u64>().ok().map(|x| x.min(SETAHUN as u64) as u32)), None => (v.trim(), None) };
        match n.to_ascii_lowercase().as_str() {
            "private" | "no-store" | "no-cache" => a.larang = true,
            "s-maxage" => a.segar = isi,
            "max-age" => umum = isi,
            "stale-while-revalidate" => a.basi = isi.unwrap_or(SETAHUN),
            _ => {}
        }
    }
    a.segar = a.segar.or(umum);
    a
}

/// Tajuk yang hanya berlaku untuk satu sambungan, termasuk yang disebut di Connection.
pub fn buang_hop(t: &mut HeaderMap) {
    let sebut: Vec<HeaderName> = t.get_all(header::CONNECTION).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')).filter_map(|n| n.trim().parse().ok()).collect();
    for n in sebut { t.remove(n); }
    for n in ["connection", "keep-alive", "proxy-connection", "proxy-authenticate", "proxy-authorization", "te", "trailer", "transfer-encoding", "upgrade"] { t.remove(n); }
}

pub fn terima_gzip(t: &HeaderMap) -> bool {
    t.get_all(header::ACCEPT_ENCODING).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')).any(|x| {
        let mut b = x.split(';').map(str::trim);
        matches!(b.next(), Some("gzip" | "x-gzip" | "*")) && !b.any(|q| q.strip_prefix("q=").and_then(|q| q.parse::<f32>().ok()) == Some(0.0))
    })
}

/// Tajuk dua jawaban sama artinya. Yang diabaikan hanya yang memang berbeda di setiap susunan, atau sudah tercermin di isinya.
pub fn sama(a: &[(HeaderName, HeaderValue)], b: &[(HeaderName, HeaderValue)]) -> bool {
    fn tetap(t: &[(HeaderName, HeaderValue)]) -> impl Iterator<Item = &(HeaderName, HeaderValue)> { t.iter().filter(|(n, _)| *n != header::ETAG && *n != header::LINK && *n != "x-nextjs-cache") }
    tetap(a).eq(tetap(b))
}

/// Isi Vary yang sudah tercakup oleh kunci simpanan. Yang lain membuat jawaban tidak boleh disimpan.
pub fn vary_aman(t: &HeaderMap, gambar: bool) -> bool {
    t.get_all(header::VARY).iter().flat_map(|v| v.to_str().unwrap_or("*").split(',')).map(|x| x.trim().to_ascii_lowercase()).all(|n| match n.as_str() {
        "" | "rsc" | "next-router-state-tree" | "next-router-prefetch" | "next-router-segment-prefetch" | "accept-encoding" | "origin" | "access-control-request-headers" | "access-control-request-method" => true,
        "accept" => gambar,
        _ => false,
    })
}
pub fn tambah_vary(t: &mut HeaderMap) {
    let ada = t.get_all(header::VARY).iter().any(|v| v.to_str().is_ok_and(|v| v.split(',').any(|x| x.trim().eq_ignore_ascii_case("accept-encoding"))));
    if ada { return; }
    let baru = match t.get(header::VARY).and_then(|v| v.to_str().ok()) { Some(v) if !v.is_empty() => format!("{v}, Accept-Encoding"), _ => "Accept-Encoding".into() };
    if let Ok(v) = HeaderValue::from_str(&baru) { t.insert(header::VARY, v); }
}

/// If-None-Match dibandingkan secara lemah, sesuai RFC 9110.
pub fn etag_cocok(t: &HeaderMap, etag: &str) -> bool {
    let polos = |s: &str| s.trim().trim_start_matches("W/").to_owned();
    let e = polos(etag);
    t.get_all(header::IF_NONE_MATCH).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')).any(|x| x.trim() == "*" || polos(x) == e)
}
pub fn punya_cookie(t: &HeaderMap, nama: impl Fn(&str) -> bool) -> bool {
    t.get_all(header::COOKIE).iter().flat_map(|v| v.as_bytes().split(|c| *c == b';')).any(|p| { let k = p.split(|c| *c == b'=').next().unwrap_or(b""); nama(String::from_utf8_lossy(k).trim()) })
}

#[cfg(test)]
mod uji {
    use super::*;
    fn t(isi: &[(&'static str, &'static str)]) -> HeaderMap { let mut h = HeaderMap::new(); for (k, v) in isi { h.append(HeaderName::from_static(k), HeaderValue::from_static(v)); } h }
    fn cc(s: &'static str) -> Aturan { aturan(&t(&[("cache-control", s)])) }
    #[test]
    fn cache_control() {
        assert_eq!(cc("s-maxage=60, stale-while-revalidate=31535940"), Aturan { segar: Some(60), basi: 31535940, larang: false });
        assert_eq!(cc("s-maxage=3600, stale-while-revalidate"), Aturan { segar: Some(3600), basi: SETAHUN, larang: false });
        assert_eq!(cc("public, max-age=2678400, must-revalidate").segar, Some(2678400));
        assert_eq!(cc("max-age=10, s-maxage=20").segar, Some(20));
        assert_eq!(cc("max-age=99999999999").segar, Some(SETAHUN));
        assert!(cc("private, no-cache, no-store, max-age=0, must-revalidate").larang && cc("S-MaxAge=5, Private").larang);
        assert_eq!(aturan(&HeaderMap::new()), Aturan::default());
        assert_eq!(cc("max-age=-5").segar, None);
    }
    #[test]
    fn gzip() {
        for x in ["gzip", "br, gzip;q=0.8", "*", "gzip, deflate, br"] { assert!(terima_gzip(&t(&[("accept-encoding", x)])), "{x}"); }
        for x in ["br", "gzip;q=0", "identity", "gzip; q=0.0"] { assert!(!terima_gzip(&t(&[("accept-encoding", x)])), "{x}"); }
        assert!(!terima_gzip(&HeaderMap::new()));
    }
    #[test]
    fn vary() {
        let n = "rsc, next-router-state-tree, next-router-prefetch, next-router-segment-prefetch, Accept-Encoding";
        assert!(vary_aman(&t(&[("vary", n)]), false) && vary_aman(&HeaderMap::new(), false));
        assert!(!vary_aman(&t(&[("vary", "Cookie")]), false) && !vary_aman(&t(&[("vary", "*")]), false) && !vary_aman(&t(&[("vary", "rsc, next-url")]), false));
        assert!(vary_aman(&t(&[("vary", "Accept")]), true) && !vary_aman(&t(&[("vary", "Accept")]), false));
        let mut h = t(&[("vary", "rsc")]); tambah_vary(&mut h); tambah_vary(&mut h);
        assert_eq!(h.get("vary").unwrap(), "rsc, Accept-Encoding");
    }
    #[test]
    fn tajuk_sama() {
        let d = |t: &[(&'static str, &'static str)]| t.iter().map(|(k, v)| (HeaderName::from_static(k), HeaderValue::from_static(v))).collect::<Vec<_>>();
        let a = d(&[("location", "/a/"), ("x-nextjs-cache", "MISS"), ("etag", "1")]);
        assert!(sama(&a, &d(&[("location", "/a/"), ("x-nextjs-cache", "HIT"), ("link", "</b>; rel=preload")])));
        for b in [d(&[("location", "/b/"), ("x-nextjs-cache", "MISS"), ("etag", "1")]), d(&[("x-nextjs-cache", "MISS")]), d(&[("location", "/a/"), ("x-azn-ragu", "1")])] { assert!(!sama(&a, &b)); }
    }
    #[test]
    fn lain() {
        let mut h = t(&[("connection", "close, x-rahasia"), ("x-rahasia", "1"), ("keep-alive", "timeout=5"), ("etag", "a")]);
        buang_hop(&mut h);
        assert_eq!(h.len(), 1);
        assert!(etag_cocok(&t(&[("if-none-match", "\"x\", W/\"abc\"")]), "\"abc\"") && etag_cocok(&t(&[("if-none-match", "*")]), "\"a\"") && !etag_cocok(&t(&[("if-none-match", "\"b\"")]), "\"a\""));
        assert!(punya_cookie(&t(&[("cookie", "a=1; __prerender_bypass=xx")]), |n| n == "__prerender_bypass") && !punya_cookie(&t(&[("cookie", "a=__prerender_bypass")]), |n| n == "__prerender_bypass"));
    }
}
