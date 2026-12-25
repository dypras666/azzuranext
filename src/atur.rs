//! Setelan: gabungan `azzuranext.json` (boleh tidak ada), variabel lingkungan, dan berkas hasil build Next.js.
use crate::{foto, rute::{self, Rute}};
use hyper::header::{HeaderName, HeaderValue};
use serde_json::Value;
use std::{collections::HashMap, fs, path::{Path, PathBuf}};

/// Server tujuan penerusan, misalnya `https://www.contoh.id`. `umum`: hanya boleh berada di internet, karena alamatnya datang dari pengunjung.
#[derive(Clone, Debug, PartialEq)]
pub struct Asal { pub tls: bool, pub nama: String, pub port: u16, pub umum: bool }

impl Asal {
    pub fn baca(s: &str) -> Option<Asal> {
        let (tls, sisa) = match s.split_once("://") { Some(("https", x)) => (true, x), Some(("http", x)) => (false, x), _ => return None };
        let sisa = sisa.trim_end_matches('/');
        let (nama, port) = match sisa.rsplit_once(':') { Some((n, p)) => (n, p.parse().ok()?), None => (sisa, if tls { 443 } else { 80 }) };
        (!nama.is_empty() && !nama.contains(['/', '?', '@'])).then(|| Asal { tls, nama: nama.into(), port, umum: false })
    }
    /// Alamat lengkap dipecah menjadi server dan jalurnya (selalu diawali garis miring).
    pub fn baca_url(s: &str) -> Option<(Asal, String)> {
        let i = s.find("://")? + 3;
        let batas = s[i..].find(['/', '?']).map_or(s.len(), |n| i + n);
        let jalur = &s[batas..];
        Some((Asal::baca(&s[..batas])?, if jalur.starts_with('/') { jalur.into() } else { format!("/{jalur}") }))
    }
    /// Isi tajuk Host: port hanya ditulis kalau bukan bawaan.
    pub fn host(&self) -> String {
        if self.port == if self.tls { 443 } else { 80 } { self.nama.clone() } else { format!("{}:{}", self.nama, self.port) }
    }
}

/// Alamat berawalan tertentu yang dijawab server lain. `ganti`: pengganti awalannya di sana, misalnya folder di penyimpanan S3.
#[derive(Debug)]
pub struct Terusan { pub awalan: String, pub asal: Asal, pub ganti: Option<String> }

/// Alamat di server data yang isinya berubah setiap ada isi baru. Lihat `pantau.rs`.
#[derive(Clone, Debug)]
pub struct Pantauan { pub asal: Asal, pub jalur: String, pub tajuk: Vec<(HeaderName, HeaderValue)>, pub abaikan: Vec<String>, pub maks: u32 }

/// Pola rute Next.js yang dibaca longgar: lebih baik mengira kena daripada terlewat.
#[derive(Debug, PartialEq)]
pub struct Pola { awalan: String, persis: bool, kecuali: Vec<String>, akhiran: String }

impl Pola {
    fn baca(pola: &str) -> Pola {
        let mut kecuali = vec![];
        // pola middleware yang lazim: /((?!api|_next/static|_next/image|favicon.ico).*)
        if let Some(isi) = pola.strip_prefix("/((?!").and_then(pilihan) {
            kecuali = isi.into_iter().map(|s| s.replace('\\', "")).filter(|s| !s.is_empty() && !s.contains(['(', '[', '*', '$', '+', '^', '?'])).map(|s| format!("/{s}")).collect();
        }
        let (awalan, persis) = awalan_pola(pola);
        // Bagian tetap di belakang parameter terakhir. Yang bentuknya tidak sederhana diabaikan.
        let sisa = pola.rfind([':', '(', '*', '{', '[', '?', '+', ')', '}', ']']).map_or("", |i| if pola[i..].starts_with(':') { pola[i + 1..].trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_') } else { &pola[i + 1..] });
        let akhiran = if sisa.bytes().all(|c| c.is_ascii_alphanumeric() || b"/-_.~".contains(&c)) { sisa.trim_end_matches('/').to_ascii_lowercase() } else { String::new() };
        Pola { awalan, persis, kecuali, akhiran }
    }
    fn semua() -> Pola { Pola { awalan: String::new(), persis: false, kecuali: vec![], akhiran: String::new() } }
    pub fn kena(&self, jalur: &str) -> bool {
        let j = jalur.to_ascii_lowercase();
        if self.persis { let j = j.trim_end_matches('/'); return j == self.awalan || j.strip_suffix("/index") == Some(&self.awalan); }
        j.starts_with(&self.awalan) && !self.kecuali.iter().any(|k| jalur.starts_with(k.as_str()))
    }
    /// Ujungnya juga cocok. Dipisah dari `kena` karena pola middleware boleh berekor `.json` atau `.rsc`.
    fn ujung(&self, jalur: &str) -> bool { jalur.contains('%') || jalur.trim_end_matches('/').to_ascii_lowercase().ends_with(&self.akhiran) }
}

/// Aturan bersyarat (`has`/`missing`): kalau permintaan membawa kuncinya, jawabannya bisa berbeda dan tidak boleh lewat simpanan.
#[derive(Debug, PartialEq)]
pub enum Kunci { Kueri(String), Tajuk(String), Cookie(String) }

/// Pilihan yang dipisah `|` sampai kurung penutupnya. Yang di dalam kurung lain, seperti `.*\.(?:png|jpg)$`, tidak ikut dipecah.
fn pilihan(s: &str) -> Option<Vec<&str>> {
    let (mut h, mut awal, mut dalam, mut kelas, mut huruf) = (vec![], 0, 0, false, s.char_indices());
    while let Some((i, c)) = huruf.next() {
        match c {
            '\\' => { huruf.next(); }
            ']' => kelas = false,
            _ if kelas => {}
            '[' => kelas = true,
            '(' => dalam += 1,
            ')' if dalam > 0 => dalam -= 1,
            ')' => { h.push(&s[awal..i]); return Some(h); }
            '|' if dalam == 0 => { h.push(&s[awal..i]); awal = i + 1; }
            _ => {}
        }
    }
    None
}

const KHUSUS: [char; 7] = [':', '(', '*', '{', '[', '?', '+'];
/// Bagian tetap di depan sebuah pola rute, sebelum parameter atau regex pertama, dan apakah itu sudah seluruh polanya. Huruf sesudah `\` dibaca apa adanya.
fn awalan_pola(s: &str) -> (String, bool) {
    let (mut h, mut huruf) = (String::new(), s.chars());
    let persis = loop {
        match huruf.next() { None => break true, Some('\\') => h.extend(huruf.next()), Some(c) if KHUSUS.contains(&c) => break false, Some(c) => h.push(c) }
    };
    // garis miring atau titik tepat di depan parameter ikut boleh tidak ada, seperti di /feed.:ext?
    (h.trim_end_matches(if persis { &['/'][..] } else { &['/', '.'] }).to_ascii_lowercase(), persis)
}

#[derive(Debug)]
pub struct Atur {
    pub akar: PathBuf,
    pub dist: PathBuf,
    pub nama_dist: String,
    pub alamat: String,
    pub port: u16,
    pub node: String,
    pub opsi_node: Vec<String>,
    pub lingkungan: Vec<(String, String)>,
    pub sebelum: Vec<String>,
    /// Halaman dinamis yang isinya hanya bergantung pada alamat: awalan jalur dan umur segarnya (detik).
    pub paksa: Vec<(String, u32)>,
    pub teruskan: Vec<Terusan>,
    /// Tujuan untuk berkas `/_next/static/` yang tidak ada di sini (misalnya build lama di server lain).
    pub hilang: Option<Asal>,
    pub tidur: u64,
    pub tunda: u64,
    pub batas_ram: u64,
    pub batas_disk: u64,
    pub serentak: usize,
    pub serentak_bot: usize,
    pub segar_bot: u32,
    /// Umur segar terpanjang (detik) untuk halaman yang alamatnya bertanggal. 0 berarti selalu mengikuti aplikasi.
    pub arsip: u32,
    /// Halaman baru per menit untuk perayap. 0 berarti tanpa batas.
    pub jatah_bot: u32,
    pub pantau: Option<Pantauan>,
    pub simpanan: PathBuf,
    // dari hasil build
    pub build: String,
    pub basis: String,
    pub garis_miring: bool,
    /// Tambalan hemat untuk Next.js (tambal.cjs) dan pemuat modulnya (muat.cjs).
    pub tambal: bool,
    pub gambar_jalur: String,
    pub gambar_format: Vec<String>,
    /// Aturan foto yang bisa diolah tanpa Node. None berarti semuanya lewat Node.
    pub foto: Option<foto::Aturan>,
    pub i18n: bool,
    pub syarat: Vec<(Pola, Kunci)>,
    pub pakai_host: bool,
    pub tajuk: Vec<Pola>,
    pub penengah: Vec<Pola>,
    /// Rute berkas buatan (robots.txt, favicon.ico, sitemap.xml) dengan umur segar dan basinya dalam detik.
    /// Next menjawabnya dengan max-age=0, padahal ia sendiri memakai salinan yang sama selama umur itu.
    pub rute: HashMap<String, (u32, u32)>,
    /// Semua rute aplikasi, untuk mengenali halaman ISR dari alamatnya.
    halaman: Vec<Rute>,
    /// Jalur yang bisa dialihkan next.config sebelum sampai ke halamannya, dan host yang disyaratkannya.
    alih: Vec<(Pola, Option<String>)>,
    /// `trailingSlash`: alamat yang ujungnya lain masih akan dialihkan Next.
    berujung_miring: bool,
}

const REDIRECT_BERKAS: &str = r"/:file((?!\.well-known(?:/.*)?)(?:[^/]+/)*[^/]+\.\w+)/";
const REDIRECT_HALAMAN: &str = r"/:notfile((?!\.well-known(?:/.*)?)(?:[^/]+/)*[^/\.]+)";

fn json(p: &Path) -> Result<Option<Value>, String> {
    match fs::read(p) {
        Ok(b) => serde_json::from_slice(&b).map(Some).map_err(|e| format!("{} bukan JSON yang sah: {e}", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{} tidak bisa dibaca: {e}", p.display())),
    }
}
fn teks(v: &Value) -> Option<String> { v.as_str().map(str::to_owned) }
fn daftar(v: &Value) -> Vec<String> { v.as_array().into_iter().flatten().filter_map(teks).collect() }

impl Atur {
    pub fn baca(akar: &Path) -> Result<Atur, String> {
        let akar = fs::canonicalize(akar).map_err(|e| format!("folder {} tidak ada: {e}", akar.display()))?;
        // di Windows, canonicalize menambah awalan yang tidak dikenal Node
        let akar = akar.to_str().and_then(|s| s.strip_prefix(r"\\?\")).map(PathBuf::from).unwrap_or(akar);
        let s = json(&akar.join("azzuranext.json"))?.unwrap_or(Value::Null);
        if !s.is_null() && !s.is_object() { return Err("azzuranext.json harus berupa objek".into()); }
        const KENAL: [&str; 22] = ["dist", "node", "opsiNode", "lingkungan", "sebelum", "simpan", "teruskan", "hilang", "tidur", "tunda", "batasRam", "batasDisk", "serentak", "serentakBot", "segarBot", "arsip", "jatahBot", "pantau", "gambar", "tambal", "folderSimpanan", "alamat"];
        if let Some(k) = s.as_object().and_then(|o| o.keys().find(|k| !KENAL.contains(&k.as_str()))) { return Err(format!("azzuranext.json: setelan \"{k}\" tidak dikenal")); }
        let angka = |k: &str, bawaan: u64| -> Result<u64, String> { match &s[k] { Value::Null => Ok(bawaan), v => v.as_u64().ok_or(format!("azzuranext.json: \"{k}\" harus angka bulat")) } };
        let asal = |k: &str, v: &Value| -> Result<Asal, String> { v.as_str().and_then(Asal::baca).ok_or(format!("azzuranext.json: \"{k}\" harus alamat server, misalnya https://www.contoh.id")) };

        let nama_dist = teks(&s["dist"]).unwrap_or(".next".into());
        let dist = akar.join(&nama_dist);
        let mut build = fs::read_to_string(dist.join("BUILD_ID")).map_err(|_| format!("{} bukan hasil build Next.js: BUILD_ID tidak ada", akar.display()))?.trim().to_owned();
        let wajib = json(&dist.join("required-server-files.json"))?.ok_or("required-server-files.json tidak ada. Build dengan output: 'standalone' dulu")?;
        let konfig = &wajib["config"];
        let rute = json(&dist.join("routes-manifest.json"))?.ok_or("routes-manifest.json tidak ada")?;
        // Dengan `deploymentId`, BUILD_ID dari Next.js 16 sama di semua build. Yang di required-server-files.json bisa dikosongkan Next.
        if let Some(d) = rute["deploymentId"].as_str() { build = format!("{build} {d}"); }

        let (mut syarat, mut pakai_host) = (vec![], false);
        let semua = [&rute["redirects"], &rute["headers"], &rute["rewrites"], &rute["rewrites"]["beforeFiles"], &rute["rewrites"]["afterFiles"], &rute["rewrites"]["fallback"]];
        for a in semua.iter().flat_map(|v| v.as_array().into_iter().flatten()).filter(|a| a["internal"] != true) {
            for h in [&a["has"], &a["missing"]].iter().flat_map(|v| v.as_array().into_iter().flatten()) {
                let k = h["key"].as_str().unwrap_or("").to_owned();
                let k = match h["type"].as_str() { Some("query") => Kunci::Kueri(k), Some("header") => Kunci::Tajuk(k.to_ascii_lowercase()), Some("cookie") => Kunci::Cookie(k), _ => { pakai_host = true; continue } };
                syarat.push((a["source"].as_str().map_or_else(Pola::semua, Pola::baca), k));
            }
        }
        // Aturan bersyarat tidak perlu dicatat: permintaan yang membawa kuncinya sudah dilewatkan ke Node oleh `syarat`. Kecuali syarat host, yang tidak diperiksa di sana.
        let alih = [&rute["redirects"], &rute["rewrites"], &rute["rewrites"]["beforeFiles"], &rute["rewrites"]["afterFiles"]].iter().flat_map(|v| v.as_array().into_iter().flatten())
            .filter(|a| a["internal"] != true && !a["has"].as_array().is_some_and(|h| h.iter().any(|h| h["type"] != "host")))
            .filter_map(|a| Some((Pola::baca(a["source"].as_str()?), a["has"][0]["value"].as_str().filter(|h| h.bytes().all(|c| c.is_ascii_alphanumeric() || b"-.".contains(&c))).map(str::to_ascii_lowercase)))).collect();
        let sumber: Vec<&str> = rute["redirects"].as_array().into_iter().flatten().filter(|a| a["internal"] == true).filter_map(|a| a["source"].as_str()).collect();
        let basis = konfig["basePath"].as_str().unwrap_or("").to_owned();
        let garis_miring = konfig["trailingSlash"] == true && basis.is_empty() && konfig["i18n"].is_null() && sumber.contains(&REDIRECT_BERKAS) && sumber.contains(&REDIRECT_HALAMAN);

        let mut penengah = vec![];
        for (berkas, kunci) in [("server/middleware-manifest.json", "middleware"), ("server/functions-config-manifest.json", "functions")] {
            let Some(m) = json(&dist.join(berkas))? else { continue };
            for (nama, isi) in m[kunci].as_object().into_iter().flatten().filter(|(n, _)| kunci == "middleware" || n.contains("middleware") || n.contains("proxy")) {
                let pola: Vec<_> = isi["matchers"].as_array().into_iter().flatten().filter_map(|x| x["originalSource"].as_str()).map(Pola::baca).collect();
                if pola.is_empty() && !nama.is_empty() { penengah.push(Pola::semua()) } else { penengah.extend(pola) }
            }
        }

        let bawaan = json(&dist.join("prerender-manifest.json"))?.unwrap_or(Value::Null);
        let setahun = crate::tajuk::SETAHUN;
        let detik = |v: &Value| v.as_u64().map_or(setahun, |n| n.min(setahun as u64) as u32);
        let rute_berkas = bawaan["routes"].as_object().into_iter().flatten().filter(|(_, v)| v["dataRoute"].is_null() && (v["initialRevalidateSeconds"] == false || v["initialRevalidateSeconds"].as_u64() > Some(0)))
            .map(|(k, v)| (format!("{basis}{k}"), (detik(&v["initialRevalidateSeconds"]), detik(&v["initialExpireSeconds"])))).collect();

        // Halaman ISR disebut di prerender-manifest. Rute lain ikut didaftar karena bisa lebih dulu cocok untuk alamat yang sama.
        // Halaman yang hanya sebagian jadi (PPR) ikut disebut di sana, padahal sisanya bergantung pada peminta.
        let utuh = |v: &Value| v["dataRoute"].is_string() && v["renderingMode"] != "PARTIALLY_STATIC" && v["experimentalPPR"] != true;
        // Alamat yang tidak ikut dibuat saat build (dynamicParams = false) masih bisa jatuh ke rewrites.fallback, lengkap dengan kuerinya.
        let jatuh = rute["rewrites"]["fallback"].as_array().is_some_and(|f| !f.is_empty());
        let isr: Vec<&str> = [&bawaan["routes"], &bawaan["dynamicRoutes"]].iter().flat_map(|v| v.as_object().into_iter().flatten()).filter(|(_, v)| utuh(v) && !(jatuh && v["fallback"] == false)).map(|(k, _)| k.as_str()).collect();
        let lain = [&rute["staticRoutes"], &rute["dynamicRoutes"]];
        let lain = lain.iter().flat_map(|v| v.as_array().into_iter().flatten()).filter_map(|v| v["page"].as_str()).filter(|p| !isr.contains(p));
        let halaman = if konfig["i18n"].is_null() { isr.iter().map(|p| (*p, true)).chain(lain.map(|p| (p, false))).filter_map(|(p, i)| Rute::baca(&format!("{basis}{p}"), i)).collect() } else { vec![] };

        let mut paksa = vec![];
        for (k, v) in s["simpan"].as_object().into_iter().flatten() {
            if !k.starts_with('/') { return Err(format!("azzuranext.json: awalan \"{k}\" di \"simpan\" harus diawali /")); }
            paksa.push((k.clone(), v.as_u64().filter(|n| (1..=86400).contains(n)).ok_or(format!("azzuranext.json: umur \"{k}\" harus 1 sampai 86400 detik"))? as u32));
        }
        paksa.sort_by_key(|(k, _)| std::cmp::Reverse(k.len()));
        let mut teruskan = vec![];
        for (k, v) in s["teruskan"].as_object().into_iter().flatten() {
            let (asal, ganti) = v.as_str().and_then(Asal::baca_url).ok_or("azzuranext.json: \"teruskan\" harus alamat server, misalnya https://www.contoh.id")?;
            let polos = ganti.trim_matches('/').is_empty();
            if !polos && !(ganti.ends_with('/') && k.ends_with('/') && !ganti.contains('?')) { return Err(format!("azzuranext.json: \"{k}\" di \"teruskan\" dan folder tujuannya harus sama-sama diakhiri /")); }
            teruskan.push(Terusan { awalan: k.clone(), asal, ganti: (!polos).then_some(ganti) });
        }

        let pantau = match &s["pantau"] {
            Value::Null => None,
            v => {
                let kenal = ["alamat", "tajuk", "abaikan", "maks"];
                if let Some(k) = v.as_object().and_then(|o| o.keys().find(|k| !kenal.contains(&k.as_str()))) { return Err(format!("azzuranext.json: \"{k}\" di \"pantau\" tidak dikenal")); }
                let (asal, jalur) = v["alamat"].as_str().and_then(Asal::baca_url).ok_or("azzuranext.json: \"alamat\" di \"pantau\" harus alamat lengkap, misalnya https://www.contoh.id/api/berita")?;
                let mut tajuk = vec![];
                for (k, i) in v["tajuk"].as_object().into_iter().flatten() {
                    // nilai rahasia cukup ditunjuk berkasnya: "@.token"
                    let i = i.as_str().unwrap_or("");
                    let i = match i.strip_prefix('@') { Some(p) => fs::read_to_string(akar.join(p)).map_err(|e| format!("{p} di \"pantau\" tidak bisa dibaca: {e}"))?.trim().to_owned(), None => i.to_owned() };
                    tajuk.push((HeaderName::try_from(k.as_str()).map_err(|_| format!("azzuranext.json: tajuk \"{k}\" di \"pantau\" tidak sah"))?, HeaderValue::try_from(i).map_err(|_| format!("azzuranext.json: isi tajuk \"{k}\" di \"pantau\" tidak sah"))?));
                }
                let maks = match &v["maks"] { Value::Null => 900, m => m.as_u64().filter(|n| (60..=86400).contains(n)).ok_or("azzuranext.json: \"maks\" di \"pantau\" harus 60 sampai 86400 detik")? as u32 };
                Some(Pantauan { asal, jalur, tajuk, abaikan: daftar(&v["abaikan"]), maks })
            }
        };

        let tajuk: Vec<_> = rute["headers"].as_array().into_iter().flatten().filter_map(|a| a["source"].as_str()).map(Pola::baca).collect();
        let gambar_jalur = konfig["images"]["path"].as_str().unwrap_or("/_next/image").trim_end_matches('/').to_owned();
        let nyala = |k: &str| match &s[k] { Value::Null | Value::Bool(true) => Ok(true), Value::Bool(false) => Ok(false), _ => Err(format!("azzuranext.json: \"{k}\" harus true atau false")) };
        let (olah, tambal) = (nyala("gambar")?, nyala("tambal")?);
        // tajuk tambahan dari next.config hanya bisa dipasang Next sendiri
        let foto = if olah && !tajuk.iter().any(|p| p.kena(&gambar_jalur)) && konfig["experimental"]["imgOptSafeMode"]["nextImage"] != true { foto::Aturan::baca(&konfig["images"]) } else { None };

        let simpanan = teks(&s["folderSimpanan"]).map(|p| akar.join(p)).unwrap_or(dist.join("cache").join("azzuranext"));
        Ok(Atur {
            alamat: teks(&s["alamat"]).or_else(|| std::env::var("AZN_ALAMAT").ok()).unwrap_or("0.0.0.0".into()),
            port: std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(3000),
            node: teks(&s["node"]).map(|n| if n.contains('/') { akar.join(n).to_string_lossy().into_owned() } else { n }).unwrap_or("node".into()),
            opsi_node: if s["opsiNode"].is_null() { vec!["--max-old-space-size=128".into(), "--max-semi-space-size=2".into()] } else { daftar(&s["opsiNode"]) },
            lingkungan: s["lingkungan"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), teks(v)?))).collect(),
            sebelum: daftar(&s["sebelum"]),
            paksa, teruskan,
            hilang: if s["hilang"].is_null() { None } else { Some(asal("hilang", &s["hilang"])?) },
            tidur: angka("tidur", 300)?, tunda: angka("tunda", 20)?,
            batas_ram: angka("batasRam", 256)?, batas_disk: angka("batasDisk", 500)? * 1048576,
            serentak: angka("serentak", 6)?.max(1) as usize, serentak_bot: angka("serentakBot", 2)?.max(1) as usize,
            segar_bot: angka("segarBot", 3600)?.min(31536000) as u32,
            arsip: angka("arsip", 0)?.min(2592000) as u32, jatah_bot: angka("jatahBot", 0)?.min(6000) as u32, pantau,
            simpanan, build, basis, garis_miring,
            tambal, gambar_jalur,
            gambar_format: daftar(&konfig["images"]["formats"]), foto,
            i18n: !konfig["i18n"].is_null(),
            syarat, pakai_host,
            berujung_miring: konfig["trailingSlash"] == true,
            tajuk, penengah, rute: rute_berkas, halaman, alih, akar, dist, nama_dist,
        })
    }
    /// Halaman yang pasti ISR, jadi isinya sama untuk semua orang.
    pub fn isr(&self, jalur: &str, host: &str) -> bool {
        let host = host.split(':').next().unwrap_or("");
        // dengan `trailingSlash`, alamat yang ujungnya mirip nama berkas justru tidak bergaris miring
        let berkas = jalur.trim_end_matches('/').rsplit('/').next().and_then(|r| r.rsplit_once('.')).is_some_and(|(n, a)| !n.is_empty() && !a.is_empty() && a.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'));
        (jalur == "/" || jalur.ends_with('/') == (self.berujung_miring && !berkas)) && rute::isr(&self.halaman, jalur).is_some()
            && !self.alih.iter().any(|(p, h)| p.kena(jalur) && p.ujung(jalur) && h.as_ref().is_none_or(|h| h.eq_ignore_ascii_case(host)))
    }
    pub fn lewat_penengah(&self, jalur: &str) -> bool { self.penengah.iter().any(|p| p.kena(jalur)) }
    /// Aturan `headers()` di next.config bisa menambah tajuk di jalur ini, jadi berkasnya jangan dilayani langsung.
    pub fn ada_tajuk(&self, jalur: &str) -> bool { self.tajuk.iter().any(|p| p.kena(jalur)) }
    pub fn umur_paksa(&self, jalur: &str) -> Option<u32> { self.paksa.iter().find(|(a, _)| jalur.starts_with(a.as_str())).map(|x| x.1) }
}

#[cfg(test)]
mod uji {
    use super::*;
    #[test]
    fn asal_dibaca() {
        assert_eq!(Asal::baca("https://www.contoh.id/"), Some(Asal { tls: true, nama: "www.contoh.id".into(), port: 443, umum: false }));
        assert_eq!(Asal::baca("http://127.0.0.1:9000").unwrap().host(), "127.0.0.1:9000");
        for x in ["ftp://a", "contoh.id", "https://", "https://a@b", "https://a/b"] { assert_eq!(Asal::baca(x), None, "{x}"); }
        let u = |s| Asal::baca_url(s).map(|(a, j)| (a.host(), j));
        assert_eq!(u("https://a.contoh/api/x?n=1"), Some(("a.contoh".into(), "/api/x?n=1".into())));
        assert_eq!((u("http://a.contoh:81"), u("http://a.contoh?n=1")), (Some(("a.contoh:81".into(), "/".into())), Some(("a.contoh".into(), "/?n=1".into()))));
        for x in ["a.contoh/x", "ftp://a/x", "https:///x", "https://a@b/x"] { assert_eq!(u(x), None, "{x}"); }
    }
    #[test]
    fn pola_longgar() {
        let p = Pola::baca("/api/:path*");
        assert!(p.kena("/api/x") && p.kena("/api") && p.kena("/API/x") && !p.kena("/berita/"));
        let p = Pola::baca("/((?!api|_next/static|_next/image|favicon.ico).*)");
        assert!(p.kena("/") && p.kena("/akun/") && !p.kena("/_next/static/a.js") && !p.kena("/api/x"));
        // potongan yang bukan teks biasa tidak boleh dianggap pengecualian
        assert!(Pola::baca("/((?!.*\\..*).*)").kena("/logo.png"));
        // yang di dalam kurung bukan pengecualian tersendiri
        for pola in ["/((?!_next/static|favicon.ico|.*\\.(?:svg|png|jpg)$).*)", "/((?!_next|[^?]*\\.(?:html?|css|js(?!on)|png|jpg)).*)", "/((?!_next|x[a|png|b]).*)", "/((?!_next|(?:a\\)|png|b)).*)"] { let p = Pola::baca(pola); assert!(p.kena("/png-ke-jpg/") && p.kena("/css-dasar/") && p.kena("/jpg/") && !p.kena("/_next/static/a.js"), "{pola}"); }
        assert!(Pola::baca("/((?!png").kena("/png/"), "kurung yang tidak ditutup");
        assert!(Pola::baca("/feed.:ext?").kena("/feed") && Pola::baca("/feed.:ext?").kena("/feed.xml") && !Pola::baca("/feed.").kena("/feed"));
        assert!(Pola::baca("/(.*)").kena("/apa/saja"));
        let p = Pola::baca("/");
        assert!(p.kena("/") && p.kena("/index") && !p.kena("/berita/"), "tanpa parameter berarti persis");
        let p = Pola::baca("/Masuk");
        assert!(p.kena("/masuk/") && p.kena("/masuk") && !p.kena("/masuk/lagi/") && !p.kena("/"));
        assert!(Pola::baca("/blog/:slug").kena("/blog/a/") && !Pola::baca("/blog/:slug").kena("/berita/a/"));
        for (pola, ya, bukan) in [("/:slug.html", "/Lama.HTML", "/a/b/"), ("/(.*)/amp", "/a/b/amp/", "/a/b/"), ("/:a(\\d+)-x/", "/12-x", "/12-y")] { let p = Pola::baca(pola); assert!(p.ujung(ya) && !p.ujung(bukan) && p.kena(bukan), "{pola}"); }
        // yang bentuknya tidak sederhana dianggap cocok dengan apa saja
        for pola in ["/:path*", "/:a{-:b}?", "/(a|b[0-9])", "/:a\\.html", "/tetap"] { assert!(Pola::baca(pola).ujung("/a/b/"), "{pola}"); }
        assert!(Pola::baca("/:slug.html").ujung("/a%2Ehtml"));
        assert!(Pola::baca("/index\\.php").kena("/index.php") && !Pola::baca("/index\\.php").kena("/index.php/a"), "huruf khusus yang ditulis apa adanya");
        assert!(Pola::baca("/arsip\\(lama\\)/:x").kena("/arsip(lama)/x") && !Pola::baca("/arsip\\(lama\\)/:x").kena("/arsip/x"));
    }
}
