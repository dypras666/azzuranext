//! Kunci simpanan: alamat ditambah ragam jawabannya (HTML, RSC, atau gambar).
use hyper::{HeaderMap, header::{ACCEPT, HeaderName, HeaderValue, USER_AGENT}};
use ring::digest::{SHA256, digest};

pub const RSC: HeaderName = HeaderName::from_static("rsc");
pub const PREFETCH: HeaderName = HeaderName::from_static("next-router-prefetch");
pub const SEGMEN: HeaderName = HeaderName::from_static("next-router-segment-prefetch");
pub const POHON: HeaderName = HeaderName::from_static("next-router-state-tree");
pub const ASAL_HALAMAN: HeaderName = HeaderName::from_static("next-url");

pub const PISAH: char = '\u{1}';

#[derive(Clone, Debug, PartialEq)]
pub enum Ragam {
    Halaman,
    Rsc { prefetch: Option<HeaderValue>, segmen: Option<HeaderValue>, pohon: Option<HeaderValue> },
    /// Format gambar yang sanggup dibuka peminta, sesuai urutan di next.config.
    Gambar(String),
}

impl Ragam {
    /// Jawaban halaman ISR tidak bergantung pada dari mana pembacanya datang: data satu segmen, atau data seluruh halaman.
    pub fn seragam(self) -> Ragam {
        match self {
            Ragam::Rsc { prefetch, segmen, .. } => if segmen.is_some() && prefetch.as_ref().is_some_and(|v| v == "1") { Ragam::Rsc { prefetch, segmen, pohon: None } } else { Ragam::Rsc { prefetch: None, segmen: None, pohon: None } },
            r => r,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kunci { pub teks: String, pub sidik: u128 }

impl Kunci {
    pub fn baru(jalur: &str, kueri: Option<&str>, ragam: &Ragam, host: &str) -> Kunci {
        // Dipisah dengan karakter yang tidak mungkin ada di alamat maupun tajuk, supaya peminta tidak bisa meniru kunci milik halaman lain.
        let r = match ragam {
            Ragam::Halaman => "H".to_owned(),
            Ragam::Gambar(f) => format!("G{PISAH}{f}"),
            Ragam::Rsc { prefetch, segmen, pohon } => {
                let t = |v: &Option<HeaderValue>| v.as_ref().map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned()).unwrap_or("-".into());
                // pohon rute bisa panjang, cukup sidiknya
                let p = pohon.as_ref().map(|v| format!("{:032x}", sidik(v.as_bytes()))).unwrap_or("-".into());
                format!("R{PISAH}{}{PISAH}{}{PISAH}{p}", t(prefetch), t(segmen))
            }
        };
        let teks = match kueri { Some(k) => format!("{r}{PISAH}{host}{PISAH}{jalur}?{k}"), None => format!("{r}{PISAH}{host}{PISAH}{jalur}") };
        Kunci { sidik: sidik(teks.as_bytes()), teks }
    }
}

/// Alamat server menurut tajuk peminta. Semua nilainya ikut byte demi byte: yang tidak tercakup di sini bisa dipakai orang luar
/// untuk mengisi simpanan milik pengunjung lain.
pub fn host(t: &HeaderMap, nama: &[HeaderName]) -> String {
    let mut h = String::new();
    for (i, n) in nama.iter().enumerate() {
        if i > 0 { h.push(PISAH); }
        for (k, v) in t.get_all(n).iter().enumerate() { if k > 0 { h.push('\u{2}'); } h.extend(v.as_bytes().iter().map(|c| *c as char)); }
    }
    h
}
pub fn sidik(b: &[u8]) -> u128 { u128::from_be_bytes(digest(&SHA256, b).as_ref()[..16].try_into().unwrap_or([0; 16])) }

/// Penanda `_rsc` yang dihitung klien Next dari tajuknya: SHA-256 dipotong 96 bit, ditulis base64url.
/// Tajuk yang tidak ada dihitung sebagai "0". Hasil kosong berarti tidak ada tajuk sama sekali.
pub fn penanda_rsc(t: &HeaderMap) -> String {
    match bahan_penanda(t) { Some(b) => base64url(&digest(&SHA256, &b).as_ref()[..12]), None => String::new() }
}
fn bahan_penanda(t: &HeaderMap) -> Option<Vec<u8>> {
    // Next hanya mengenal nilai 1 sampai 4 untuk prefetch, selain itu dianggap tidak ada
    let p = t.get(PREFETCH).filter(|v| matches!(v.as_bytes(), b"1" | b"2" | b"3" | b"4")).map(|v| v.as_bytes());
    let lain = [t.get(SEGMEN), t.get(POHON), t.get(ASAL_HALAMAN)];
    if p.is_none() && lain.iter().all(Option::is_none) { return None; }
    let mut b = p.unwrap_or(b"0").to_vec();
    for v in lain { b.push(b','); b.extend_from_slice(v.map(|v| v.as_bytes()).unwrap_or(b"0")); }
    Some(b)
}
/// Bentuk lama (djb2 basis 36, 5 huruf) masih diterima Next untuk klien tanpa konteks aman.
fn penanda_lama(t: &HeaderMap) -> String {
    let Some(b) = bahan_penanda(t) else { return String::new() };
    let mut n = b.iter().fold(5381u32, |h, c| h.wrapping_mul(33).wrapping_add(*c as u32));
    let mut s = vec![];
    loop { s.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]); n /= 36; if n == 0 { break; } }
    s.iter().rev().take(5).map(|c| *c as char).collect()
}
/// Permintaan RSC yang penandanya tidak cocok akan di-redirect Next, jadi tidak boleh dijawab dari simpanan.
pub fn penanda_cocok(t: &HeaderMap, rsc: Option<&str>) -> bool { rsc.is_some_and(|r| r == penanda_rsc(t) || r == penanda_lama(t)) }

fn base64url(b: &[u8]) -> String {
    const H: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::with_capacity(b.len() * 4 / 3 + 3);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..=c.len() { s.push(H[(n >> (18 - 6 * i) & 63) as usize] as char); }
    }
    s
}

/// Peminta yang tidak pilih-pilih jenis isi: `*/*`, atau tidak menyebut apa pun.
pub fn terima_semua(t: &HeaderMap) -> bool { t.get(ACCEPT).is_none_or(|v| v.to_str().is_ok_and(|a| a.is_empty() || a.split(',').any(|x| x.trim() == "*/*"))) }

/// Ragam dari tajuk permintaan. `format` adalah daftar format gambar di next.config.
pub fn ragam(t: &HeaderMap, gambar: bool, format: &[String]) -> Ragam {
    if gambar {
        let a = t.get(ACCEPT).and_then(|v| v.to_str().ok()).unwrap_or("");
        return Ragam::Gambar(format.iter().filter(|f| a.contains(f.as_str())).cloned().collect::<Vec<_>>().join(","));
    }
    if t.get(RSC).is_none_or(|v| v != "1") { return Ragam::Halaman; }
    Ragam::Rsc { prefetch: t.get(PREFETCH).cloned(), segmen: t.get(SEGMEN).cloned(), pohon: t.get(POHON).cloned() }
}

/// Siapa yang meminta, menurut tajuknya. Menentukan seberapa baru jawabannya perlu, bukan apa isinya.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Peminta {
    Orang,
    /// Mesin pencari dan pratinjau tautan: hasilnya dilihat orang.
    Pencari,
    /// Bot lain, seperti alat SEO, pengumpul data AI, dan skrip.
    Perayap,
}
pub fn peminta(t: &HeaderMap) -> Peminta {
    // nama perayapnya ditulis lengkap, karena browser buatan perusahaan yang sama dipakai orang
    const PENCARI: [&str; 35] = ["googlebot", "google-", "-google", "googleother", "bingbot", "bingpreview", "yandex.com/bots", "duckduckbot", "applebot", "baiduspider", "slurp", "sogou web", "yeti/", "seznambot", "qwantbot", "qwantify", "externalhit", "facebookcatalog", "whatsapp", "telegrambot", "twitterbot", "linkedinbot", "slackbot", "discordbot", "pinterestbot", "pinterest/0",
        "bravebot", "facebot", "redditbot", "mastodon/", "slack-imgproxy", "microsoftpreview", "skypeuripreview", "yahoo link preview", "snap url preview"];
    const LAIN: [&str; 18] = ["bot", "crawl", "spider", "externalagent", "preview", "python", "curl/", "wget", "go-http", "java/", "okhttp", "scrapy", "headless", "feed", "monitor", "lighthouse", "archiver", "http-client"];
    let mut u = t.get(USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    // merek ponsel yang kebetulan memuat kata bot
    if u.contains("cubot") { u = u.replace("cubot", ""); }
    if PENCARI.iter().any(|k| u.contains(k)) { Peminta::Pencari } else if u.is_empty() || LAIN.iter().any(|k| u.contains(k)) || menyamar(t, &u) { Peminta::Perayap } else { Peminta::Orang }
}
/// Skrip yang mengaku Chrome. Di alamat https, Chrome selalu mengirim Sec-Fetch-*, jadi yang tidak membawanya pasti tiruan.
/// WebView dan browser di dalam aplikasi menambah tanda di User-Agent-nya dan tidak ikut diperiksa, karena aplikasinya kadang mengambil halaman lebih dulu dengan cara sendiri.
fn menyamar(t: &HeaderMap, ua: &str) -> bool {
    if ua.contains(" version/") || ["sec-fetch-mode", "sec-fetch-site", "sec-fetch-dest"].iter().any(|n| t.contains_key(*n)) { return false; }
    let versi = || ua.split_once(" chrome/").and_then(|(_, v)| v.split('.').next()?.parse::<u32>().ok());
    t.contains_key("sec-ch-ua") || t.get("x-forwarded-proto").is_some_and(|v| v == "https") && ua.ends_with(" safari/537.36") && versi().is_some_and(|v| v >= 90)
}

#[cfg(test)]
mod uji {
    use super::*;
    fn t(isi: &[(&'static str, &'static str)]) -> HeaderMap { isi.iter().map(|(k, v)| (HeaderName::from_static(k), HeaderValue::from_static(v))).collect() }
    #[test]
    fn penanda() {
        assert_eq!(penanda_rsc(&t(&[("rsc", "1")])), "");
        // nilai asli dari browser yang membuka situs Next.js 16.5
        let asli = |s: &'static str| t(&[("rsc", "1"), ("next-router-prefetch", "1"), ("next-router-segment-prefetch", s), ("next-url", "/category/pesawaran")]);
        for (s, h) in [("/_tree", "IvzWVKE77vVaLxp3"), ("/_index", "SF-OO3yfkQUuyB10"), ("/__PAGE__", "9Vk-MfAb0v8fl2m5")] { assert_eq!(penanda_rsc(&asli(s)), h); }
        let a = asli("/_tree");
        assert!(penanda_cocok(&a, Some(&penanda_rsc(&a))) && penanda_cocok(&a, Some(&penanda_lama(&a))));
        assert!(!penanda_cocok(&a, Some("salah")) && !penanda_cocok(&a, None));
        // nilai prefetch yang tidak dikenal dihitung 0
        assert_eq!(bahan_penanda(&t(&[("next-router-prefetch", "9"), ("next-url", "/")])).unwrap(), b"0,0,0,/");
    }
    #[test]
    fn base64() { for (a, b) in [("", ""), ("f", "Zg"), ("fo", "Zm8"), ("foo", "Zm9v"), ("\u{3ff}\u{3ff}", "z7_Pvw")] { assert_eq!(base64url(a.as_bytes()), b); } }
    #[test]
    fn ragam_dan_kunci() {
        let f = vec!["image/avif".to_owned(), "image/webp".to_owned()];
        assert_eq!(ragam(&t(&[("accept", "image/webp,*/*")]), true, &f), Ragam::Gambar("image/webp".into()));
        assert_eq!(ragam(&t(&[("accept", "text/html")]), false, &f), Ragam::Halaman);
        let r1 = ragam(&t(&[("rsc", "1"), ("next-router-prefetch", "1")]), false, &f);
        let r2 = ragam(&t(&[("rsc", "1")]), false, &f);
        let k = |r: &Ragam, q| Kunci::baru("/a/", q, r, "").sidik;
        assert!(k(&r1, None) != k(&r2, None) && k(&r1, None) != k(&Ragam::Halaman, None) && k(&r1, None) != k(&r1, Some("page=2")));
        assert_eq!(k(&r1, None), k(&r1, None));
        let s = |x: &[(&'static str, &'static str)]| ragam(&t(&[&[("rsc", "1")], x].concat()), false, &f).seragam();
        assert_eq!(s(&[("next-router-state-tree", "[1]"), ("next-router-prefetch", "1")]), r2);
        assert_eq!(s(&[("next-router-segment-prefetch", "/_tree")]), r2, "tanpa prefetch 1, segmennya diabaikan Next");
        assert!(matches!(s(&[("next-router-segment-prefetch", "/_tree"), ("next-router-prefetch", "1"), ("next-router-state-tree", "[1]")]), Ragam::Rsc { segmen: Some(_), pohon: None, .. }));
        let h = |host: &str, j: &str| Kunci::baru(j, None, &Ragam::Halaman, host).sidik;
        assert!(h("contoh.id/a", "/b/") != h("contoh.id", "/a/b/"), "host tidak bisa menyamar jadi jalur");
    }
    #[test]
    fn host_byte_demi_byte() {
        const N: [HeaderName; 2] = [hyper::header::HOST, HeaderName::from_static("x-forwarded-host")];
        let h = |x: &[&'static [u8]]| { let mut t = t(&[("host", "contoh.id")]); for v in x { t.append("x-forwarded-host", HeaderValue::from_bytes(v).unwrap()); } host(&t, &N) };
        assert_eq!(h(&[]), "contoh.id\u{1}");
        for x in [&[&b"jahat.contoh/?\xe9="[..]][..], &[b"", b"jahat.contoh"], &[b"jahat.contoh"], &[b"", b""]] { assert_ne!(h(x), h(&[]), "{x:?}"); }
        assert_ne!(h(&[b"a", b"b"]), h(&[b"ab"]));
    }
    #[test]
    fn golongan_peminta() {
        let peminta = |u: &'static str| peminta(&t(&[("user-agent", u)]));
        for u in ["Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)", "Mozilla/5.0 (compatible; bingbot/2.0)", "facebookexternalhit/1.1", "WhatsApp/2.23", "AdsBot-Google (+http://www.google.com/adsbot.html)", "Pinterest/0.2 (+https://www.pinterest.com/bot.html)", "DuckDuckBot/1.1; (+http://duckduckgo.com/duckduckbot.html)", "Mozilla/5.0 (compatible; YandexImages/3.0; +http://yandex.com/bots)",
            "Mozilla/5.0 (compatible; redditbot/1.0; +http://www.reddit.com/feedback)", "Mozilla/5.0 (Windows NT 6.1; WOW64) SkypeUriPreview Preview/0.5", "Mozilla/5.0 (compatible; Bravebot/1.0; +https://search.brave.com/help/brave-search-crawler)", "Mastodon/4.5.0 (http.rb/5.2.0; +https://contoh.id/; Bot)"] { assert_eq!(peminta(u), Peminta::Pencari, "{u}"); }
        for u in ["", "Mozilla/5.0 (compatible; AhrefsBot/7.0; +http://ahrefs.com/robot/)", "Mozilla/5.0 (compatible; SemrushBot/7~bl)", "meta-externalagent/1.1", "curl/8.0", "python-requests/2"] { assert_eq!(peminta(u), Peminta::Perayap, "{u}"); }
        for u in ["Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 Chrome/140.0 Mobile Safari/537.36", "Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X) AppleWebKit/605.1.15 [FBAN/FBIOS;FBAV/500]",
            "Mozilla/5.0 (Linux; Android 12; CUBOT NOTE 30 Build/SP1A; wv) AppleWebKit/537.36 Version/4.0 Chrome/140.0 Mobile Safari/537.36", "Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 Version/4.0 Chrome/140.0 Mobile DuckDuckGo/5 Safari/537.36",
            "Mozilla/5.0 (Linux; Android 14; wv) AppleWebKit/537.36 Version/4.0 Chrome/140.0 Mobile Safari/537.36 [Pinterest/Android]", "Mozilla/5.0 (Linux; Android 9) AppleWebKit/537.36 Chrome/97.0 Mobile Safari/537.36 baiduboxapp/13.10"] { assert_eq!(peminta(u), Peminta::Orang, "{u}"); }
        let dengan = |ua: &'static str, lain: &[(&'static str, &'static str)]| super::peminta(&t(&[&[("user-agent", ua)], lain].concat()));
        const CHROME: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36";
        const WEBVIEW: &str = "Mozilla/5.0 (Linux; Android 14; SM-A055F Build/UP1A; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/140.0.0.0 Mobile Safari/537.36";
        let (https, ch) = (("x-forwarded-proto", "https"), ("sec-ch-ua", "\"Chromium\";v=\"158\""));
        assert_eq!(dengan(CHROME, &[https, ch, ("sec-fetch-mode", "navigate")]), Peminta::Orang);
        for t in [&[https][..], &[https, ch], &[ch]] { assert_eq!(dengan(CHROME, t), Peminta::Perayap); }
        assert_eq!(dengan(CHROME, &[("accept-language", "id")]), Peminta::Orang, "alamat http tidak membawa Sec-Fetch");
        for t in [&[https][..], &[https, ch], &[ch]] { assert_eq!(dengan(WEBVIEW, t), Peminta::Orang); }
        assert_eq!(dengan("Mozilla/5.0 (Windows NT 6.1) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/72.0.3626.121 Safari/537.36", &[https]), Peminta::Orang, "Chrome lama belum mengenalnya");
    }
}
