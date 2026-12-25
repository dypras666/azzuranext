//! Meniru `/_next/image` untuk foto dari server yang diizinkan di next.config, supaya Node dan sharp tidak perlu bekerja.
//! Yang tidak biasa (alamat ditolak, pengalihan, SVG, animasi, galat) tetap diserahkan ke Node, jadi jawabannya sama dengan Next.js.
use crate::{atur::Asal, jalur::buka_persen, tajuk::SETAHUN};
use hyper::header::HeaderValue;
use serde_json::Value;

/// Bagian `images` di next.config yang menentukan gambar mana yang boleh diolah.
#[derive(Debug)]
pub struct Aturan {
    lebar: Vec<u32>,
    mutu: Vec<u32>,
    jauh: Vec<Pola>,
    ip_dalam: bool,
    pub svg: bool,
    /// Umur simpanan terpendek (detik).
    pub umur: u32,
    pub batas: usize,
    pub csp: Option<HeaderValue>,
    sifat: String,
}

/// Satu `remotePatterns`. Hanya bentuk yang lazim: host persis, `*.host`, atau `**.host`, dan jalur persis atau diakhiri `/**`.
#[derive(Debug)]
struct Pola { tls: Option<bool>, host: String, bintang: u8, port: Option<Option<u16>>, jalur: String, bebas: bool, kueri: Option<String> }

#[derive(Debug, PartialEq)]
pub struct Minta { pub asal: Asal, pub jalur: String, pub lebar: u32, pub mutu: u8, nama: String }

/// Alamat http(s) yang sudah pasti ditulis baku. Yang bentuknya meragukan dikembalikan None.
fn urai(u: &str) -> Option<(bool, String, Option<u16>, String, String)> {
    let (tls, sisa) = match u.split_once("://")? { ("https", s) => (true, s), ("http", s) => (false, s), _ => return None };
    let i = sisa.find(['/', '?', '#']).unwrap_or(sisa.len());
    let (host, sisa) = sisa.split_at(i);
    let (host, port) = match host.split_once(':') { Some((h, p)) => (h, Some(p.parse::<u16>().ok()?)), None => (host, None) };
    if host.is_empty() || !host.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'.' || c == b'-') || !host.contains(|c: char| c.is_ascii_lowercase()) { return None; }
    let port = port.filter(|p| *p != if tls { 443 } else { 80 });
    let (jalur, kueri) = match sisa.split_once('?') { Some((j, k)) => (j, format!("?{k}")), None => (sisa, String::new()) };
    let jalur = if jalur.is_empty() { "/" } else { jalur };
    // huruf di luar ASCII dan spasi ditulis %XX seperti di browser
    let baku = |s: &str| -> Option<String> {
        let mut h = String::with_capacity(s.len());
        for c in s.bytes() {
            match c {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'%' | b'/' | b'?' | b'!' | b'$' | b'&' | b'(' | b')' | b'*' | b'+' | b',' | b';' | b'=' | b':' | b'@' => h.push(c as char),
                b' ' | 128.. => h.push_str(&format!("%{c:02X}")),
                _ => return None,
            }
        }
        Some(h)
    };
    let jalur = baku(jalur)?;
    let titik = |r: &str| { let r = r.to_ascii_lowercase().replace("%2e", "."); r == "." || r == ".." };
    if jalur.split('/').any(titik) { return None; }
    Some((tls, host.to_owned(), port, jalur, baku(&kueri)?))
}

impl Pola {
    fn baca(v: &Value) -> Option<Pola> {
        let t = |k: &str| v[k].as_str();
        let polos = |s: &str| !s.contains(['*', '?', '[', ']', '{', '}', '(', ')', '!', '+', '@', '\\', '|']);
        let h = t("hostname")?;
        let (bintang, host) = if let Some(h) = h.strip_prefix("**.") { (2, h) } else if let Some(h) = h.strip_prefix("*.") { (1, h) } else { (0, h) };
        let (jalur, bebas) = match t("pathname") { None | Some("**" | "/**") => ("/", true), Some(p) => match p.strip_suffix("**") { Some(a) if a.ends_with('/') => (a, true), _ => (p, false) } };
        let tls = match t("protocol").map(|p| p.trim_end_matches(':')) { None => None, Some("https") => Some(true), Some("http") => Some(false), Some(_) => return None };
        let port = match t("port") { None => None, Some("") => Some(None), Some(p) => Some(Some(p.parse().ok()?)) };
        (polos(host) && polos(jalur)).then(|| Pola { tls, host: host.into(), bintang, port, jalur: jalur.into(), bebas, kueri: t("search").map(Into::into) })
    }
    fn cocok(&self, tls: bool, host: &str, port: Option<u16>, jalur: &str, kueri: &str) -> bool {
        let h = match self.bintang { 0 => host == self.host, n => host.strip_suffix(&self.host).and_then(|d| d.strip_suffix('.')).is_some_and(|d| !d.is_empty() && !d.starts_with('.') && (n == 2 || !d.contains('.'))) };
        h && self.tls.is_none_or(|t| t == tls) && self.port.is_none_or(|p| p == port) && self.kueri.as_ref().is_none_or(|k| k == kueri)
            && if self.bebas { jalur.len() > self.jalur.len() && jalur.starts_with(&self.jalur) } else { jalur == self.jalur }
    }
}

impl Aturan {
    /// None kalau gambarnya tidak diolah Next, atau pengolahnya bukan yang bawaan.
    pub fn baca(g: &Value) -> Option<Aturan> {
        if g["unoptimized"] == true || g["customCacheHandler"] == true || g["loader"].as_str().is_some_and(|l| l != "default") || g["loaderFile"].as_str().is_some_and(|l| !l.is_empty()) { return None; }
        // Next.js 15 ke bawah belum mengenal larangan ke jaringan dalam. `maximumRedirects` lahir bersamanya di 16.0.
        let ip_dalam = g["dangerouslyAllowLocalIP"] == true || g["dangerouslyAllowLocalIP"].is_null() && g["maximumRedirects"].is_null();
        let angka = |k: &str| -> Vec<u32> { g[k].as_array().into_iter().flatten().filter_map(|n| n.as_u64().map(|n| n as u32)).collect() };
        let mut jauh: Vec<Pola> = g["remotePatterns"].as_array().into_iter().flatten().filter_map(Pola::baca).collect();
        jauh.extend(g["domains"].as_array().into_iter().flatten().filter_map(|d| Some(Pola { tls: None, host: d.as_str()?.into(), bintang: 0, port: None, jalur: "/".into(), bebas: true, kueri: None })));
        Some(Aturan {
            lebar: [angka("deviceSizes"), angka("imageSizes")].concat(), mutu: angka("qualities"), jauh, ip_dalam, svg: g["dangerouslyAllowSVG"] == true,
            umur: g["minimumCacheTTL"].as_u64().unwrap_or(14400).min(SETAHUN as u64) as u32, batas: g["maximumResponseBody"].as_u64().unwrap_or(50_000_000).min(50_000_000) as usize,
            csp: g["contentSecurityPolicy"].as_str().filter(|c| !c.is_empty()).and_then(|c| HeaderValue::from_str(c).ok()), sifat: g["contentDispositionType"].as_str().unwrap_or("attachment").into(),
        })
    }
    /// Kueri `url=..&w=..&q=..`. None berarti serahkan ke Node, termasuk semua yang salah, supaya pesan galatnya tetap dari Next.
    pub fn minta(&self, kueri: &str) -> Option<Minta> {
        let (mut url, mut w, mut q) = (None, None, None);
        for p in kueri.split('&') {
            let (k, v) = p.split_once('=')?;
            let tempat = match k { "url" => &mut url, "w" => &mut w, "q" => &mut q, _ => return None };
            if tempat.replace(v).is_some() { return None; }
        }
        let bulat = |s: Option<&str>| s.filter(|s| (1..6).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit()))?.parse::<u32>().ok();
        let (lebar, mutu) = (bulat(w)?, bulat(q)?);
        if !self.lebar.contains(&lebar) || !(1..=100).contains(&mutu) || !self.mutu.is_empty() && !self.mutu.contains(&mutu) { return None; }
        let u = buka_persen(&url?.replace('+', " "))?;
        if u.len() > 3072 { return None; }
        let (tls, host, port, jalur, kueri) = urai(&u)?;
        if !self.jauh.iter().any(|p| p.cocok(tls, &host, port, &jalur, &kueri)) { return None; }
        let nama = jalur.rsplit('/').next().and_then(|n| n.split('.').next()).unwrap_or("").bytes().map(|c| if c.is_ascii_alphanumeric() || c == b'_' { c as char } else { '-' }).collect();
        Some(Minta { asal: Asal { tls, nama: host, port: port.unwrap_or(if tls { 443 } else { 80 }), umum: !self.ip_dalam }, jalur: format!("{jalur}{kueri}"), lebar, mutu: mutu as u8, nama })
    }
    pub fn sifat(&self, m: &Minta, jenis: &str) -> HeaderValue {
        let nama = if m.nama.is_empty() { "image" } else { &m.nama };
        HeaderValue::from_str(&format!("{}; filename=\"{nama}.{}\"", self.sifat, akhiran(jenis))).unwrap_or(HeaderValue::from_static("attachment"))
    }
}
fn akhiran(jenis: &str) -> &str { match jenis { "image/jpeg" => "jpeg", _ => jenis.strip_prefix("image/").unwrap_or("bin") } }

#[cfg(test)]
mod uji {
    use super::*;
    fn aturan() -> Aturan {
        Aturan::baca(&serde_json::json!({ "dangerouslyAllowLocalIP": false, "deviceSizes": [640, 960], "imageSizes": [128], "qualities": [75], "loader": "default", "loaderFile": "", "minimumCacheTTL": 100, "contentDispositionType": "attachment", "contentSecurityPolicy": "script-src 'none'",
            "remotePatterns": [{ "protocol": "https", "hostname": "s3.contoh", "pathname": "/ember/**" }, { "hostname": "**.cdn.contoh" }, { "hostname": "*.satu.contoh", "port": "" }, { "protocol": "http", "hostname": "lokal", "port": "3000", "pathname": "/a.jpg" }, { "hostname": "{a,b}.contoh" }] })).unwrap()
    }
    #[test]
    fn alamat_yang_diolah() {
        let a = aturan();
        let m = |u: &str| a.minta(&format!("q=75&url={u}&w=640"));
        let x = m("https%3A%2F%2Fs3.contoh%2Fember%2F2020%2F08%2FIMG-1.2.jpg").unwrap();
        assert_eq!((x.asal.host(), x.asal.umum, x.jalur.as_str(), x.lebar, x.mutu), ("s3.contoh".into(), true, "/ember/2020/08/IMG-1.2.jpg", 640, 75));
        assert_eq!(a.sifat(&x, "image/webp"), "attachment; filename=\"IMG-1.webp\"");
        assert_eq!(m("https://s3.contoh/ember/foto%2520a%20b-%C3%A9.jpg").unwrap().jalur, "/ember/foto%20a%20b-%C3%A9.jpg");
        assert!(m("https://a.b.cdn.contoh/x.png").is_some() && m("http://a.cdn.contoh:81/x.png?v=1").is_some() && m("https://a.satu.contoh/x").is_some() && m("http://lokal:3000/a.jpg").is_some());
        for u in ["https://s3.contoh/lain/a.jpg", "http://s3.contoh/ember/a.jpg", "https://s3.contoh/ember/", "https://s3.contoh/ember/../lain/a.jpg", "https://s3.contoh/ember/%252e%252e/a.jpg", "https://cdn.contoh/x", "https://a.b.satu.contoh/x", "https://a.satu.contoh:81/x", "http://lokal:3000/b.jpg",
            "https://jahat.contoh/ember/a.jpg", "https://s3.contoh@jahat.contoh/ember/a.jpg", "https://S3.contoh/ember/a.jpg", "https://a.contoh/x", "//s3.contoh/ember/a.jpg", "/lokal.jpg", "ftp://s3.contoh/ember/a", "https://127.0.0.1/ember/a.jpg", "https://s3.contoh/ember/a%5Cb.jpg", "https://s3.contoh/ember/a.jpg%23x", "%zz"] { assert_eq!(m(u), None, "{u}"); }
    }
    #[test]
    fn jaringan_dalam_menurut_versi_next() {
        for (g, boleh) in [(serde_json::json!({ "dangerouslyAllowLocalIP": true, "maximumRedirects": 3 }), true), (serde_json::json!({ "dangerouslyAllowLocalIP": false, "maximumRedirects": 3 }), false),
            (serde_json::json!({ "maximumRedirects": 3 }), false), (serde_json::json!({ "dangerouslyAllowLocalIP": null }), true), (serde_json::json!({}), true)] { assert_eq!(Aturan::baca(&g).unwrap().ip_dalam, boleh, "{g}"); }
    }
    #[test]
    fn ukuran_dan_mutu() {
        let (a, u) = (aturan(), "url=https://s3.contoh/ember/a.jpg");
        assert!(a.minta(&format!("{u}&w=128&q=75")).is_some());
        for k in ["w=641&q=75", "w=640&q=80", "w=640", "w=640&q=75&w=640", "w=640&q=75&x=1", "w=0640&q=x", "w=-1&q=75", "w=640&q=", "q=75"] { assert_eq!(a.minta(&format!("{u}&{k}")), None, "{k}"); }
        assert_eq!(a.minta("w=640&q=75"), None);
        for g in [serde_json::json!({ "unoptimized": true }), serde_json::json!({ "loader": "custom" }), serde_json::json!({ "loaderFile": "./a.js" })] { assert!(Aturan::baca(&g).is_none()); }
    }
}
