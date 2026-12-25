//! Pelayan utama: memutuskan dari mana setiap permintaan dijawab.
//! Urutannya: server lain, berkas statis, redirect garis miring, simpanan, baru Node.
use crate::{angka::{Angka, tambah}, atur::{Asal, Atur, Kunci as Syarat, Terusan}, badan::{Badan, kumpul, kumpul_semua}, berkas::{self, Berkas}, foto, gambar, jalur, kunci::{self, Kunci, Peminta, Ragam}, mesin::{Jaga, Mesin}, padat, pantau::Pantau, sidik, simpan::{Isi, Simpanan, Temu, kini}, tajuk::{self, RAGU, SETAHUN}, terus::Terus};
use bytes::Bytes;
use hyper::{HeaderMap, Method, Request, Response, StatusCode, Uri, Version, body::Incoming, header::{self, HeaderName, HeaderValue}, http::response::Parts};
use std::{cell::{Cell, RefCell}, collections::{HashMap, HashSet, VecDeque}, convert::Infallible, rc::Rc, time::{Duration, Instant, UNIX_EPOCH}};
use tokio::{sync::{Notify, Semaphore, oneshot, watch}, task::{spawn_blocking, spawn_local}, time::{sleep_until, timeout}};

const DARI: HeaderName = HeaderName::from_static("x-dari");
const CACHE_NEXT: HeaderName = HeaderName::from_static("x-nextjs-cache");
const PRERENDER: HeaderName = HeaderName::from_static("x-nextjs-prerender");
/// Alamat server menurut peminta dan proxy di depan. Rute buatan sendiri bisa menulisnya di jawaban, jadi ikut menentukan kunci simpanan.
const ASAL_PEMINTA: [HeaderName; 4] = [header::HOST, HeaderName::from_static("x-forwarded-host"), HeaderName::from_static("x-forwarded-proto"), HeaderName::from_static("x-forwarded-port")];
/// Jawaban lebih besar dari ini dialirkan saja, tidak disimpan.
const BATAS_ISI: usize = 8 << 20;
const ANTRE_MAKS: usize = 300;
/// Foto asal yang lebih besar dari ini diserahkan ke Node.
const BATAS_FOTO: usize = 20 << 20;
/// Foto asli yang lebih besar dari ini tidak dikirim utuh ke bot, tetapi dikecilkan dulu.
const BATAS_FOTO_UTUH: u64 = 512 << 10;
const JAM: u32 = 3600;
const HARI: u32 = 24 * JAM;
/// Setelah gagal disegarkan, halaman yang sama baru dicoba lagi setelah selama ini.
const COBA_LAGI: u32 = 60;
const WEBP: &str = "image/webp";
/// Untuk halaman yang pasti disimpan: dianggap bot oleh Next, sehingga HTML-nya langsung lengkap tanpa potongan susulan.
const UA_HALAMAN: &str = "Mozilla/5.0 (compatible; azzuranext; Bingbot)";
const UA_RSC: &str = "Mozilla/5.0 (X11; Linux aarch64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

/// Yang perlu diketahui untuk menyusun ulang satu jawaban tanpa peminta aslinya. `paksa` dipakai kalau jawabannya tidak menyebut umur.
/// `isr`: rutenya sudah pasti ISR, jadi tajuk dan kueri peminta tidak berpengaruh dan selalu dibuat seragam.
/// Kunci `utama` hanya berisi jalur, untuk halaman ISR. Kunci `penuh` memuat host dan kueri, karena rute buatan sendiri bisa menulis keduanya di jawabannya.
#[derive(Clone)]
struct Tugas { jalur: String, kueri: Option<String>, ragam: Ragam, asal: Vec<(HeaderName, HeaderValue)>, paksa: Option<Umur>, isr: bool, utama: Kunci, penuh: Kunci }

/// `Ada` disertai siapa yang membuatnya, untuk tajuk x-dari.
enum Hasil { Ada(Rc<Isi>, &'static str), Lewat(Box<Response<Badan>>), Gagal(String) }
#[derive(Clone, Copy)]
struct Umur { segar: u32, basi: u32, tanpa_kueri: bool }

/// Mengatur laju halaman baru untuk perayap: digilir merata, dan yang antreannya terlalu panjang diminta kembali nanti.
struct Laju { sela: Option<Duration>, berikut: Cell<Instant> }
impl Laju {
    fn baru(per_menit: u32) -> Laju { Laju { sela: (per_menit > 0).then(|| Duration::from_secs(60) / per_menit), berikut: Cell::new(Instant::now()) } }
    /// Begitu pelayan ditutup, yang masih antre langsung dilepas supaya tidak menahannya.
    async fn giliran(&self, tutup: &watch::Sender<bool>) -> bool {
        let Some(sela) = self.sela else { return true };
        let t = self.berikut.get().max(Instant::now());
        if t.saturating_duration_since(Instant::now()) > Duration::from_secs(20) { return false; }
        self.berikut.set(t + sela);
        let mut tanda = tutup.subscribe();
        tokio::select! { _ = sleep_until(t.into()) => true, _ = tanda.wait_for(|x| *x) => false }
    }
    /// Giliran tanpa menunggu, untuk menyegarkan salinan yang ada.
    fn langsung(&self) -> bool {
        let Some(sela) = self.sela else { return true };
        let (kini, boleh) = (Instant::now(), self.berikut.get() <= Instant::now());
        if boleh { self.berikut.set(kini + sela); }
        boleh
    }
}

pub struct Pelayan {
    pub atur: Rc<Atur>,
    berkas: HashMap<String, Berkas>,
    pub simpanan: Rc<Simpanan>,
    pub mesin: Rc<Mesin>,
    terus: Terus,
    pub angka: Rc<Angka>,
    terbang: RefCell<HashMap<u128, Rc<Notify>>>,
    tak_tersimpan: RefCell<HashSet<u128>>,
    antre: RefCell<VecDeque<Tugas>>,
    ada_tugas: Notify,
    pantau: Option<Rc<Pantau>>,
    laju: Laju,
    /// Jatah tersendiri untuk peta situs dan RSS, sama besarnya, supaya tetap baru walau perayap sedang ramai.
    laju_umpan: Laju,
    /// Berisi true begitu pelayan mulai ditutup.
    pub tutup: watch::Sender<bool>,
    /// Banyaknya foto yang boleh diambil dan dikecilkan bersamaan.
    ambil_foto: Semaphore,
    olah_foto: Semaphore,
}

/// Selama ini dipegang, permintaan yang sama menunggu hasilnya, tidak ikut menyusun.
struct Terbang { p: Rc<Pelayan>, sidik: u128 }
impl Drop for Terbang { fn drop(&mut self) { if let Some(n) = self.p.terbang.borrow_mut().remove(&self.sidik) { n.notify_waiters(); } } }

fn polos(status: StatusCode, jenis: &'static str, isi: impl Into<Bytes>) -> Response<Badan> {
    let mut j = Response::new(Badan::isi(isi));
    *j.status_mut() = status;
    j.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(jenis));
    j.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    j
}
fn repot() -> Response<Badan> {
    let mut j = polos(StatusCode::SERVICE_UNAVAILABLE, "text/html; charset=utf-8", "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><title>Sebentar ya</title><p>Halaman sedang disiapkan. Coba muat ulang beberapa detik lagi.");
    j.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("5"));
    j
}
fn nanti() -> Response<Badan> {
    let mut j = polos(StatusCode::TOO_MANY_REQUESTS, "text/plain; charset=utf-8", "Terlalu banyak halaman baru. Coba lagi nanti.");
    j.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("300"));
    j
}
/// Salinan yang hanya cukup untuk bot. Cache bersama di depan tidak boleh memberikannya ke orang.
fn khusus_bot(mut j: Response<Badan>) -> Response<Badan> { j.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store")); j }
/// Kalimatnya sama dengan jawaban Next untuk foto yang tidak ada di server asalnya.
fn foto_salah(s: StatusCode) -> Response<Badan> { polos(s, "text/plain; charset=utf-8", "\"url\" parameter is valid but upstream response is invalid") }
/// Isi dari Node yang diteruskan langsung ke peminta.
fn dijaga(awal: Option<Bytes>, sisa: Incoming, jaga: Jaga) -> Badan { Badan::Alir { awal, sisa, arus: Some(jaga.arus.clone()), jaga: Some(Box::new(jaga)) } }
/// Gangguan sesaat di Node atau server data, bukan kabar tentang halamannya. Selain itu, jawaban yang tidak bisa disimpan berarti salinan lamanya dibuang.
fn sesaat(s: StatusCode) -> bool { s.is_server_error() || matches!(s.as_u16(), 408 | 413 | 414 | 421 | 429 | 431) }
/// Peta situs, RSS, JSON, dan data lain dibaca program demi kabar terbaru, jadi perayap pun tidak diberi salinan yang terlalu tua.
fn umpan(i: &Isi) -> bool {
    let j = i.tajuk.iter().find(|(n, _)| n == header::CONTENT_TYPE).and_then(|(_, v)| v.to_str().ok()).unwrap_or("");
    i.status == 200 && !["text/html", "application/xhtml", "text/x-component", "image/"].iter().any(|x| j.starts_with(x))
}
/// Host yang hilang ditolak Node, dan yang ganda atau janggal bisa mengacaukan aplikasinya. Permintaan seperti itu boleh dijawab dari simpanan, tetapi tidak boleh mengubahnya.
fn alamat_wajar(t: &HeaderMap) -> bool {
    let sah = |v: &HeaderValue, lain: &[u8]| v.as_bytes().iter().all(|c| c.is_ascii_alphanumeric() || b".-:[]_".contains(c) || lain.contains(c));
    let mut host = t.get_all(header::HOST).iter();
    host.next().is_some_and(|v| !v.is_empty() && sah(v, b"")) && host.next().is_none()
        && ASAL_PEMINTA.iter().flat_map(|n| t.get_all(n)).try_fold(0, |n, v| sah(v, b", ").then_some(n + v.len())).is_some_and(|n| n <= 1024)
}
fn teks<'a>(t: &'a HeaderMap, n: impl header::AsHeaderName) -> &'a str { t.get(n).and_then(|v| v.to_str().ok()).unwrap_or("") }
fn nilai(s: &str) -> HeaderValue { HeaderValue::from_str(s).unwrap_or(HeaderValue::from_static("")) }

impl Pelayan {
    pub fn baru(atur: Rc<Atur>, simpanan: Rc<Simpanan>, mesin: Rc<Mesin>, angka: Rc<Angka>) -> Rc<Pelayan> {
        let berkas = berkas::kumpul(&atur);
        let pantau = atur.pantau.clone().map(|a| Pantau::baru(a, simpanan.folder().join("pantauan")));
        let [laju, laju_umpan] = [(); 2].map(|_| Laju::baru(atur.jatah_bot));
        let p = Rc::new(Pelayan { atur, berkas, simpanan, mesin, terus: Terus::default(), angka, terbang: Default::default(), tak_tersimpan: Default::default(), antre: Default::default(), ada_tugas: Notify::new(), pantau, laju, laju_umpan, tutup: watch::Sender::new(false), ambil_foto: Semaphore::new(6), olah_foto: Semaphore::new(2) });
        spawn_local(p.clone().penyegar());
        p
    }
    pub fn jumlah_berkas(&self) -> usize { self.berkas.len() }

    pub async fn layani(self: Rc<Self>, p: Request<Incoming>) -> Result<Response<Badan>, Infallible> {
        tambah(&self.angka.semua, 1);
        let kepala = *p.method() == Method::HEAD;
        let mut j = self.pilih(p).await;
        if kepala && let Badan::Penuh(b) = j.body_mut() {
            let n = b.take().map_or(0, |b| b.len());
            if n > 0 { j.headers_mut().insert(header::CONTENT_LENGTH, HeaderValue::from(n)); }
        }
        Ok(j)
    }

    async fn pilih(self: &Rc<Self>, p: Request<Incoming>) -> Response<Badan> {
        let a = &self.atur;
        let ambil = matches!(*p.method(), Method::GET | Method::HEAD);
        let (j, kueri) = (p.uri().path().to_owned(), p.uri().query().map(str::to_owned));
        if !j.starts_with('/') { return polos(StatusCode::BAD_REQUEST, "text/plain; charset=utf-8", "alamat tidak sah"); }
        if let Some(x) = a.teruskan.iter().find(|x| j.starts_with(x.awalan.as_str())) {
            // `..` tidak boleh menembus ke folder lain di sana
            return if jalur::naik(&j[x.awalan.len()..]) { polos(StatusCode::NOT_FOUND, "text/plain; charset=utf-8", "Not Found") } else if x.ganti.is_some() && ambil { self.ke_gudang(x, p).await } else { self.ke_asal(&x.asal, p).await };
        }
        let langsung = !a.lewat_penengah(&j);
        if langsung && !a.ada_tajuk(&j) {
            if ambil {
                if let Some(x) = self.statis(&j, p.headers()).await { tambah(&self.angka.berkas, 1); return x; }
                if j.strip_prefix(a.basis.as_str()).is_some_and(|j| j.starts_with("/_next/static/")) {
                    return match &a.hilang { Some(asal) if !jalur::naik(&j) => self.ke_asal(asal, p).await, _ => polos(StatusCode::NOT_FOUND, "text/plain; charset=utf-8", "Not Found") };
                }
            }
            if a.garis_miring && !p.headers().contains_key("x-nextjs-data") && let Some(tujuan) = jalur::garis_miring(&j, kueri.as_deref()) {
                tambah(&self.angka.alih, 1);
                let mut x = Response::new(Badan::isi(tujuan.clone()));
                *x.status_mut() = StatusCode::PERMANENT_REDIRECT;
                x.headers_mut().insert("refresh", nilai(&format!("0;url={tujuan}")));
                x.headers_mut().insert(header::LOCATION, nilai(&tujuan));
                x.headers_mut().insert(DARI, HeaderValue::from_static("alih"));
                return x;
            }
        }
        if langsung && ambil && self.boleh_simpan(p.headers(), &j, kueri.as_deref()) { self.lewat_simpanan(p, j, kueri).await } else { self.ke_node(p).await }
    }

    /// Permintaan yang jawabannya bisa berbeda karena hal di luar kunci simpanan langsung diserahkan ke Node.
    fn boleh_simpan(&self, t: &HeaderMap, j: &str, kueri: Option<&str>) -> bool {
        let a = &self.atur;
        let dalam = |n: &str| ["x-middleware-", "x-prerender-", "x-next-", "x-nextjs-", "x-invoke-", "x-matched-path", "next-action", "next-resume", "x-now-"].iter().any(|x| n.starts_with(x));
        let bersyarat = || a.syarat.iter().filter(|(p, _)| p.kena(j)).any(|(_, k)| match k {
            Syarat::Kueri(n) => jalur::punya_kueri(kueri, n),
            Syarat::Tajuk(n) => t.contains_key(n.as_str()),
            Syarat::Cookie(n) => tajuk::punya_cookie(t, |x| x == n),
        });
        !(t.contains_key(header::AUTHORIZATION) || t.contains_key(header::ORIGIN) || a.i18n && j == "/"
            || t.keys().any(|n| dalam(n.as_str()))
            || tajuk::punya_cookie(t, |n| n == "__prerender_bypass" || n == "__next_preview_data")
            || t.get(kunci::RSC).is_some_and(|v| v != "1" || !kunci::penanda_cocok(t, jalur::pisah_rsc(kueri).1))
            || bersyarat())
    }

    async fn lewat_simpanan(self: &Rc<Self>, p: Request<Incoming>, j: String, kueri: Option<String>) -> Response<Badan> {
        let (a, t) = (&self.atur, p.headers());
        let gambar = j.trim_end_matches('/') == a.gambar_jalur;
        let siapa = kunci::peminta(t);
        let mut ragam = kunci::ragam(t, gambar, &a.gambar_format);
        // Bot biasanya meminta `*/*`. Mereka cukup diberi salinan WebP yang sudah ada, atau foto aslinya.
        let seadanya = siapa != Peminta::Orang && a.foto.is_some() && ragam == Ragam::Gambar(String::new()) && kunci::terima_semua(t);
        if seadanya { ragam = Ragam::Gambar(WEBP.into()); }
        let k = match &ragam { Ragam::Rsc { .. } => jalur::pisah_rsc(kueri.as_deref()).0, Ragam::Gambar(_) => kueri.as_deref().map(jalur::kueri_urut), Ragam::Halaman => kueri.clone().filter(|k| !k.is_empty()) };
        let asal: Vec<_> = ASAL_PEMINTA.iter().flat_map(|n| t.get_all(n).iter().map(|v| (n.clone(), v.clone()))).collect();
        let host = if gambar { String::new() } else { kunci::host(t, &ASAL_PEMINTA) };
        let paksa = if let Some(&(segar, basi)) = a.rute.get(j.trim_end_matches('/')) { Some(Umur { segar, basi, tanpa_kueri: true }) } else {
            // simpan paksa hanya untuk alamat polos atau bernomor halaman, supaya kueri acak tidak memenuhi disk
            a.umur_paksa(&j).filter(|_| k.as_deref().is_none_or(|k| k.strip_prefix("page=").is_some_and(|n| !n.is_empty() && n.len() < 6 && n.bytes().all(|c| c.is_ascii_digit()))))
                .map(|d| Umur { segar: d, basi: (d * 10).max(600), tanpa_kueri: false })
        };
        // berkas di public didahulukan Next sebelum rute dinamis, dan bisa diminta sepotong-sepotong
        let isr = !gambar && a.isr(&j, teks(t, header::HOST)) && !jalur::buka_persen(&j).is_some_and(|n| self.berkas.contains_key(&n));
        if isr { ragam = ragam.seragam(); }
        let mut tugas = Tugas { isr, utama: Kunci::baru(&j, None, &ragam, if a.pakai_host { &host } else { "" }), penuh: Kunci::baru(&j, Some(k.as_deref().unwrap_or("")), &ragam, &host), jalur: j, kueri: k, ragam, asal, paksa };
        let temu = self.cari(&tugas).await;
        // Salinan bersama hanya ada kalau Node sudah menyebut halamannya ISR. Jadi yang diminta lagi cukup alamat polosnya, supaya salinan itu juga yang diperbarui.
        let bersama = !tugas.isr && temu.as_ref().is_some_and(|(_, s)| *s == tugas.utama.sidik);
        let kueri = if bersama { tugas.isr = true; tugas.kueri.take() } else { None };
        if let Some((x, sidik)) = &temu && !x.hangus {
            let umur = kini().saturating_sub(x.waktu);
            let segar = self.segar(&x.isi, &tugas.jalur);
            if !x.usang && umur <= segar { tambah(&self.angka.simpanan, 1); return self.sajikan(&x.isi, "HIT", "simpanan", t); }
            // Salinan yang belum terlalu tua sudah cukup untuk bot, tidak perlu menyusun ulang demi mereka. Untuk arsip batasnya sepuluh kali umur segarnya.
            let arsip = if segar > x.isi.segar { segar.saturating_mul(10).min(30 * HARI) } else { 0 };
            // Alamat yang tadinya tidak ada bisa jadi baru terbit, jadi 404 lama tidak dipertahankan untuk mesin pencari dan pratinjau tautan.
            let ada = x.isi.status == 200;
            let umpan = umpan(&x.isi);
            let cukup = !x.usang && !x.isi.ragu() && umur < match siapa { Peminta::Pencari if ada => a.segar_bot.max(arsip), Peminta::Perayap => a.segar_bot.max(if umpan { 0 } else if ada { 30 * HARI } else { HARI }), _ => 0 };
            if cukup || umur <= segar.saturating_add(x.isi.basi) {
                // menyegarkan demi perayap juga memakai jatahnya
                let segarkan = !cukup && alamat_wajar(t) && (siapa != Peminta::Perayap || if umpan { &self.laju_umpan } else { &self.laju }.langsung());
                if segarkan { self.segarkan(tugas, *sidik); }
                tambah(&self.angka.basi, 1);
                let j = self.sajikan(&x.isi, "STALE", "simpanan-basi", t);
                return if segarkan || siapa == Peminta::Orang { j } else { khusus_bot(j) };
            }
            if !x.usang && !x.isi.ragu() && self.masih_berlaku(x.waktu).await { tambah(&self.angka.simpanan, 1); return self.sajikan(&x.isi, "HIT", "simpanan", t); }
            if self.simpanan.ditunda(*sidik) { tambah(&self.angka.basi, 1); return self.sajikan(&x.isi, "STALE", "simpanan-darurat", t); }
        }
        if seadanya && let Some(j) = self.foto_utuh(&tugas, p.method(), t).await { return j; }
        if !gambar && !alamat_wajar(t) { return self.ke_node(p).await; }
        // robots.txt dan peta situs bawaan hanya beberapa, dan memang dibuat untuk perayap, jadi tidak dibatasi
        if siapa == Peminta::Perayap && tugas.paksa.is_none_or(|u| !u.tanpa_kueri) {
            let lama = if temu.is_none() && tugas.ragam == Ragam::Halaman { self.halaman_lama(&tugas).await } else { None };
            // Peta situs lain, RSS, dan JSON disusun lagi selama jatahnya sendiri masih ada.
            if !(temu.as_ref().map(|(x, _)| &x.isi).or(lama.as_ref()).is_some_and(|i| umpan(i)) && self.laju_umpan.langsung()) {
                // halaman dari build sebelumnya sudah cukup untuk perayap
                if let Some(i) = &lama { tambah(&self.angka.basi, 1); return khusus_bot(self.sajikan(i, "STALE", "simpanan-lama", t)); }
                if !self.laju.giliran(&self.tutup).await {
                    // salinan yang sudah tua sekali masih lebih berguna daripada penolakan
                    if let Some((x, _)) = &temu && !x.hangus && !x.isi.ragu() && x.isi.status < 400 { tambah(&self.angka.basi, 1); return khusus_bot(self.sajikan(&x.isi, "STALE", "simpanan-basi", t)); }
                    tambah(&self.angka.ditolak, 1);
                    return nanti();
                }
                // selagi menunggu giliran, halamannya bisa jadi sudah disusun untuk peminta lain
                if let Some((x, _)) = self.cari(&tugas).await && !x.usang && !x.hangus && kini().saturating_sub(x.waktu) <= x.isi.segar.min(30) { tambah(&self.angka.simpanan, 1); return self.sajikan(&x.isi, "HIT", "simpanan", t); }
            }
        }
        let ((kepala, _), bot) = (p.into_parts(), siapa != Peminta::Orang);
        let ulang = bersama.then(|| Tugas { isr: false, kueri, ..tugas.clone() });
        let cadangan = (siapa == Peminta::Perayap && temu.is_none() && tugas.ragam == Ragam::Halaman).then(|| tugas.clone());
        let hasil = match (self.susun(tugas, kepala.headers.clone(), bot).await, ulang) {
            // Halaman yang tadinya sama untuk semua orang ternyata sekarang bergantung pada pemintanya: salinannya dibuang, lalu diminta lagi atas nama peminta ini.
            (Hasil::Lewat(x), Some(t)) if !sesaat(x.status()) => {
                // jawaban pertama masih memegang izin ke Node
                drop(x);
                self.simpanan.hapus(t.utama.sidik);
                self.susun(t, kepala.headers.clone(), bot).await
            }
            (h, _) => h,
        };
        if let Hasil::Gagal(e) = &hasil { tambah(&self.angka.gagal, 1); eprintln!("{} gagal disusun: {e}", kepala.uri.path()); }
        // Node atau server data bermasalah setelah build baru: untuk perayap, salinan dari build sebelumnya masih lebih berguna.
        let gangguan = match &hasil { Hasil::Gagal(_) => true, Hasil::Lewat(x) => sesaat(x.status()), Hasil::Ada(..) => false };
        if gangguan && let Some(c) = cadangan && let Some(i) = self.halaman_lama(&c).await { tambah(&self.angka.basi, 1); return khusus_bot(self.sajikan(&i, "STALE", "simpanan-lama", &kepala.headers)); }
        match (hasil, temu) {
            (Hasil::Ada(i, dari), _) => self.sajikan(&i, "MISS", dari, &kepala.headers),
            (Hasil::Lewat(x), _) => { tambah(&self.angka.lewat, 1); self.alirkan(*x, &kepala.headers, &kepala.method) }
            (Hasil::Gagal(_), Some((x, s))) => { self.simpanan.batal_antre(s, COBA_LAGI); self.sajikan(&x.isi, "STALE", "simpanan-darurat", &kepala.headers) }
            (Hasil::Gagal(_), None) => repot(),
        }
    }

    /// Umur segar yang berlaku. Artikel lama jarang berubah, jadi yang alamatnya bertanggal boleh dipakai lebih lama: 2% dari umurnya.
    fn segar(&self, i: &Isi, jalur: &str) -> u32 {
        if self.atur.arsip == 0 || i.segar == 0 || i.status != 200 || i.ragu() { return i.segar; }
        i.segar.max(jalur::umur_tanggal(jalur, kini()).map_or(0, |u| (u / 50).min(self.atur.arsip)))
    }
    async fn masih_berlaku(&self, waktu: u32) -> bool { match &self.pantau { Some(p) => p.tetap_sejak(waktu).await, None => false } }

    async fn cari(&self, t: &Tugas) -> Option<(Temu, u128)> {
        if let Some(x) = self.simpanan.ambil(&t.utama).await { return Some((x, t.utama.sidik)); }
        // Foto dari build sebelumnya masih berlaku. Gambar lokal tidak, karena isi `public` bisa berganti dengan nama yang sama, kecuali impor statis dan unggahan di `teruskan`.
        let berganti = |u: &str| jalur::buka_persen(u).is_none_or(|u| u.starts_with('/') && !u.contains("/_next/static/") && !self.atur.teruskan.iter().any(|x| u.starts_with(x.awalan.as_str())));
        if matches!(t.ragam, Ragam::Gambar(_)) && !t.kueri.as_deref().is_some_and(|k| k.split('&').filter_map(|x| x.strip_prefix("url=")).any(berganti)) { self.simpanan.wariskan(&t.penuh).await; }
        self.simpanan.ambil(&t.penuh).await.map(|x| (x, t.penuh.sidik))
    }

    async fn halaman_lama(&self, t: &Tugas) -> Option<Rc<Isi>> {
        if let Some(i) = self.simpanan.halaman_lama(&t.utama).await { return Some(i); }
        self.simpanan.halaman_lama(&t.penuh).await
    }

    async fn susun(self: &Rc<Self>, t: Tugas, asli: HeaderMap, bot: bool) -> Hasil {
        let sidik = if t.isr { t.utama.sidik } else { t.penuh.sidik };
        // Halaman yang ternyata tidak boleh disimpan tidak perlu saling menunggu, hasilnya toh tidak bisa dibagi.
        let bisa_dibagi = !self.tak_tersimpan.borrow().contains(&sidik);
        let kembar = if bisa_dibagi { self.terbang.borrow().get(&sidik).cloned() } else { None };
        if let Some(n) = kembar {
            let _ = timeout(Duration::from_secs(60), n.notified()).await;
            if let Some((x, _)) = self.cari(&t).await && !x.hangus && kini().saturating_sub(x.waktu) <= x.isi.segar.max(5) { return Hasil::Ada(x.isi, "simpanan"); }
        }
        let sendiri = bisa_dibagi && !self.terbang.borrow().contains_key(&sidik);
        let terbang = sendiri.then(|| { self.terbang.borrow_mut().insert(sidik, Rc::new(Notify::new())); Terbang { p: self.clone(), sidik } });
        // Dikerjakan terpisah dari peminta: kalau ia pergi di tengah jalan, hasilnya tetap tersimpan.
        let (ke, dari) = oneshot::channel();
        let s = self.clone();
        spawn_local(async move {
            let h = s.kerjakan(&t, Some(asli), bot).await;
            s.catat_tersimpan(sidik, &h);
            drop(terbang);
            let _ = ke.send(h);
        });
        dari.await.unwrap_or(Hasil::Gagal("dibatalkan".into()))
    }

    fn catat_tersimpan(&self, sidik: u128, h: &Hasil) {
        let mut x = self.tak_tersimpan.borrow_mut();
        match h {
            Hasil::Ada(..) => { x.remove(&sidik); }
            Hasil::Lewat(_) => { if x.len() >= 2000 { x.clear(); } x.insert(sidik); }
            Hasil::Gagal(_) => {}
        }
    }

    fn permintaan(&self, t: &Tugas, asli: Option<HeaderMap>) -> Result<Request<Badan>, String> {
        // Tajuk peminta hanya dipakai kalau belum tentu disimpan. Selain itu dibuat seragam supaya salinannya netral, dan isi yang tidak berubah bisa dikenali.
        // Range ikut diteruskan: jawaban sebagian (206) tidak pernah disimpan, dan halaman biasa toh dijawab utuh.
        let terima = match &t.ragam { Ragam::Gambar(f) if !f.is_empty() => Some(nilai(&format!("{f},image/*;q=0.8"))), _ => None };
        let mut h = match asli.filter(|_| t.paksa.is_none() && !t.isr) {
            Some(mut h) => { tajuk::buang_hop(&mut h); for n in [header::IF_NONE_MATCH, header::IF_MODIFIED_SINCE, header::IF_MATCH, header::IF_UNMODIFIED_SINCE, header::ACCEPT_ENCODING, header::CONTENT_LENGTH] { h.remove(n); } if let Some(v) = terima { h.insert(header::ACCEPT, v); } h }
            None => {
                let mut h = HeaderMap::new();
                h.extend(t.asal.iter().cloned());
                h.insert(header::USER_AGENT, HeaderValue::from_static(if matches!(t.ragam, Ragam::Rsc { .. }) { UA_RSC } else { UA_HALAMAN }));
                h.insert(header::ACCEPT, terima.unwrap_or(HeaderValue::from_static("*/*")));
                h
            }
        };
        // Next menulis kueri di data halaman ISR, lalu salinannya terbaca semua orang. Jadi yang diminta selalu alamat polosnya.
        let mut kueri = t.kueri.clone().filter(|_| !t.isr).unwrap_or_default();
        if let Ragam::Rsc { prefetch, segmen, pohon } = &t.ragam {
            h.remove(kunci::ASAL_HALAMAN);
            h.insert(kunci::RSC, HeaderValue::from_static("1"));
            for (n, v) in [(kunci::PREFETCH, prefetch), (kunci::SEGMEN, segmen), (kunci::POHON, pohon)] { if let Some(v) = v { h.insert(n, v.clone()); } }
            if !kueri.is_empty() { kueri.push('&'); }
            kueri = format!("{kueri}_rsc={}", kunci::penanda_rsc(&h));
        }
        let uri: Uri = if kueri.is_empty() { t.jalur.parse() } else { format!("{}?{kueri}", t.jalur).parse() }.map_err(|_| "alamat tidak sah".to_owned())?;
        let mut p = Request::new(Badan::kosong());
        (*p.uri_mut(), *p.headers_mut()) = (uri, h);
        Ok(p)
    }

    async fn kerjakan(self: &Rc<Self>, t: &Tugas, asli: Option<HeaderMap>, bot: bool) -> Hasil {
        match self.dari_foto(t).await { Some(h) => h, None => self.dari_node(t, asli, bot).await }
    }

    async fn minta_foto(&self, m: &foto::Minta, cara: Method, t: Option<&HeaderMap>) -> Result<Response<Badan>, String> {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, nilai(&m.asal.host()));
        h.insert(header::USER_AGENT, HeaderValue::from_static("azzuranext"));
        h.insert(header::ACCEPT, HeaderValue::from_static("image/*"));
        for n in [header::IF_NONE_MATCH, header::IF_MODIFIED_SINCE] { if let Some(v) = t.and_then(|t| t.get(&n)) { h.insert(n, v.clone()); } }
        let mut q = Request::new(Badan::kosong());
        (*q.method_mut(), *q.uri_mut(), *q.headers_mut()) = (cara, m.jalur.parse().map_err(|_| "alamat tidak sah".to_owned())?, h);
        self.terus.minta(&m.asal, q).await
    }
    fn tajuk_foto(a: &foto::Aturan, m: &foto::Minta, jenis: Option<&'static str>, umur: u32) -> Vec<(HeaderName, HeaderValue)> {
        let mut h = vec![(header::VARY, HeaderValue::from_static("Accept")), (header::CACHE_CONTROL, nilai(&format!("public, max-age={umur}, must-revalidate")))];
        let Some(jenis) = jenis else { return h };
        h.extend([(header::CONTENT_TYPE, HeaderValue::from_static(jenis)), (header::CONTENT_DISPOSITION, a.sifat(m, jenis))]);
        h.extend(a.csp.clone().map(|c| (header::CONTENT_SECURITY_POLICY, c)));
        h
    }

    /// Mengambil dan mengecilkan foto tanpa Node, dengan hasil dan tajuk seperti `/_next/image`. None berarti biar Node yang mengerjakan.
    async fn dari_foto(&self, t: &Tugas) -> Option<Hasil> {
        let a = self.atur.foto.as_ref()?;
        let webp = match &t.ragam { Ragam::Gambar(f) if f.is_empty() => false, Ragam::Gambar(f) if f == WEBP => true, _ => return None };
        let m = a.minta(t.kueri.as_deref()?)?;
        let izin = self.ambil_foto.acquire().await.ok()?;
        let ambil = async {
            let (k, b) = self.minta_foto(&m, Method::GET, None).await?.into_parts();
            if !k.status.is_success() || k.headers.contains_key(header::CONTENT_ENCODING) { return Ok((k, None)); }
            Ok::<_, String>((k, Some(kumpul_semua(b, a.batas.min(BATAS_FOTO)).await)))
        };
        let (k, isi) = match timeout(Duration::from_secs(30), ambil).await {
            Ok(Ok(x)) => x,
            // sertifikat dari CA sendiri hanya dikenal Node, lewat NODE_EXTRA_CA_CERTS
            Ok(Err(e)) if e.starts_with("TLS ") => return None,
            Ok(Err(e)) => return Some(Hasil::Gagal(e)),
            Err(_) => return Some(Hasil::Gagal("foto terlalu lama diambil".into())),
        };
        let isi = match isi {
            Some(Ok(b)) => b,
            Some(Err(_)) => return None,
            None if k.status.is_client_error() => return Some(Hasil::Lewat(Box::new(foto_salah(k.status)))),
            None if k.status.is_server_error() => return Some(Hasil::Gagal(format!("{} menjawab {}", m.asal.nama, k.status.as_u16()))),
            None => return None,
        };
        let umur = tajuk::aturan(&k.headers).segar.unwrap_or(0).max(a.umur);
        let (asal, lebar, mutu, atur) = (isi.clone(), m.lebar as usize, m.mutu, gambar::Setelan { svg: a.svg, ..Default::default() });
        let jadi = { let _giliran = self.olah_foto.acquire().await.ok()?; spawn_blocking(move || gambar::olah(&asal, lebar, mutu, webp, &atur)).await.ok()? };
        let (badan, jenis, umur) = match jadi {
            gambar::Hasil::Baru(b, jenis) => (Bytes::from(b), jenis, umur),
            gambar::Hasil::Asal(jenis, gagal) => (isi, jenis, if gagal { a.umur } else { umur }),
            gambar::Hasil::Tolak(s, pesan) => return Some(Hasil::Lewat(Box::new(polos(StatusCode::from_u16(s).unwrap_or(StatusCode::BAD_REQUEST), "text/plain; charset=utf-8", pesan)))),
            gambar::Hasil::Node => return None,
        };
        drop(izin);
        tambah(&self.angka.gambar, 1);
        let mut tajuk = Self::tajuk_foto(a, &m, Some(jenis), umur);
        tajuk.push((CACHE_NEXT, HeaderValue::from_static("MISS")));
        if badan.len() > BATAS_ISI {
            let mut j = Response::new(Badan::isi(badan));
            j.headers_mut().extend(tajuk);
            return Some(Hasil::Lewat(Box::new(j)));
        }
        let etag = kunci::sidik(&badan) as u64;
        Some(Hasil::Ada(self.simpanan.taruh(&t.penuh, Isi { status: 200, tajuk, badan, gzip: false, tanpa_kueri: false, waktu: kini(), segar: umur, basi: 0, etag }), "gambar"))
    }

    /// Foto asli untuk bot: tidak ada yang perlu dikecilkan maupun disimpan demi mereka. None kalau jawabannya di luar dugaan.
    async fn foto_utuh(&self, t: &Tugas, cara: &Method, h: &HeaderMap) -> Option<Response<Badan>> {
        let a = self.atur.foto.as_ref()?;
        let m = a.minta(t.kueri.as_deref()?)?;
        let (k, b) = self.minta_foto(&m, cara.clone(), Some(h)).await.ok()?.into_parts();
        if k.status.is_client_error() { return Some(foto_salah(k.status)); }
        let jenis = ["image/jpeg", "image/png", WEBP, "image/gif"].into_iter().find(|j| teks(&k.headers, header::CONTENT_TYPE) == *j);
        let muat = || teks(&k.headers, header::CONTENT_LENGTH).parse::<u64>().is_ok_and(|n| n <= BATAS_FOTO_UTUH);
        let jenis = match k.status { StatusCode::OK if !k.headers.contains_key(header::CONTENT_ENCODING) && muat() => Some(jenis?), StatusCode::NOT_MODIFIED => None, _ => return None };
        tambah(&self.angka.foto, 1);
        let mut j = Response::new(b);
        *j.status_mut() = k.status;
        let h = j.headers_mut();
        for (n, v) in Self::tajuk_foto(a, &m, jenis, tajuk::aturan(&k.headers).segar.unwrap_or(0).max(a.umur)) { h.insert(n, v); }
        for n in [header::CONTENT_LENGTH, header::ETAG, header::LAST_MODIFIED] { if let Some(v) = k.headers.get(&n) { h.insert(n, v.clone()); } }
        // jenisnya kata server asal, jadi browser dilarang menebak sendiri
        h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
        h.insert(DARI, HeaderValue::from_static("asal"));
        Some(j)
    }

    /// Meminta satu jawaban ke Node, lalu menyimpannya kalau boleh.
    async fn dari_node(self: &Rc<Self>, t: &Tugas, asli: Option<HeaderMap>, bot: bool) -> Hasil {
        let p = match self.permintaan(t, asli) { Ok(p) => p, Err(e) => return Hasil::Gagal(e) };
        let (j, jaga) = match self.mesin.minta(p, bot).await { Ok(x) => x, Err(e) => return Hasil::Gagal(e) };
        let (mut k, sisa) = j.into_parts();
        let ragu = k.headers.remove(RAGU).is_some();
        // Halaman galat, atau yang disusun selagi server data gagal, tidak boleh menggantikan salinan yang bagus.
        if (ragu || k.status.is_server_error()) && let Some((x, s)) = self.cari(t).await && !x.hangus && x.isi.status == 200 && !x.isi.ragu() && (k.status.is_server_error() || self.simpanan.tahan_ragu(s)) {
            return Hasil::Gagal(if ragu { "server data sedang gagal, salinan lama dipertahankan".into() } else { format!("Node menjawab {}", k.status.as_u16()) });
        }
        let umur = self.umur(&k, t).map(|u| if ragu { Umur { segar: u.segar.min(COBA_LAGI), basi: 0, ..u } } else { u });
        tajuk::buang_hop(&mut k.headers);
        let Some(u) = umur else { return Hasil::Lewat(Box::new(Response::from_parts(k, dijaga(None, sisa, jaga)))) };
        let isi = match timeout(Duration::from_secs(60), kumpul(sisa, BATAS_ISI)).await {
            Err(_) => return Hasil::Gagal("isi halaman terputus".into()),
            Ok(Err(e)) => return Hasil::Gagal(e.to_string()),
            Ok(Ok(Err((awal, sisa)))) => return Hasil::Lewat(Box::new(Response::from_parts(k, dijaga(Some(awal), sisa, jaga)))),
            Ok(Ok(Ok(b))) => b,
        };
        drop(jaga);
        tambah(&self.angka.disusun, 1);
        let sudah = k.headers.remove(header::CONTENT_ENCODING).is_some();
        let padatkan = !sudah && isi.len() > 1024 && padat::layak(teks(&k.headers, header::CONTENT_TYPE));
        let html = !sudah && teks(&k.headers, header::CONTENT_TYPE).starts_with("text/html");
        let etag = html.then(|| sidik::halaman(&isi)).flatten().unwrap_or_else(|| kunci::sidik(&isi) as u64);
        if padatkan || sudah { tajuk::tambah_vary(&mut k.headers); }
        let mut tajuk: Vec<_> = k.headers.iter().filter(|(n, _)| **n != header::DATE && **n != header::CONTENT_LENGTH).map(|(n, v)| (n.clone(), v.clone())).collect();
        if ragu { tajuk.push((RAGU, HeaderValue::from_static("1"))); }
        // Next menulis kueri di data halamannya. Selama rutenya belum pasti ISR, yang berkueri tidak boleh menjadi salinan bersama.
        let bersama = u.tanpa_kueri && (t.isr || t.kueri.is_none() || t.paksa.is_some_and(|p| p.tanpa_kueri));
        let kunci = if bersama { &t.utama } else { &t.penuh };
        let mut baru = Isi { status: k.status.as_u16(), tajuk, badan: isi, gzip: padatkan || sudah, tanpa_kueri: u.tanpa_kueri, waktu: kini(), segar: u.segar, basi: u.basi, etag };
        if let Some(lama) = self.simpanan.ambil(kunci).await && lama.isi.etag == etag && lama.isi.status == baru.status && lama.isi.segar == baru.segar && tajuk::sama(&lama.isi.tajuk, &baru.tajuk) {
            tambah(&self.angka.tetap, 1);
            self.simpanan.masih_sama(kunci.sidik);
            return Hasil::Ada(lama.isi, "node");
        }
        if padatkan {
            let b = baru.badan;
            baru.badan = match spawn_blocking(move || padat::gzip(&b, 6)).await { Ok(b) => b.into(), Err(_) => return Hasil::Gagal("gagal memadatkan".into()) };
        }
        Hasil::Ada(self.simpanan.taruh(kunci, baru), "node")
    }

    /// Berapa lama jawaban ini boleh disimpan. None berarti tidak boleh.
    fn umur(&self, k: &Parts, t: &Tugas) -> Option<Umur> {
        let h = &k.headers;
        if h.contains_key(header::SET_COOKIE) || !tajuk::vary_aman(h, matches!(t.ragam, Ragam::Gambar(_))) || !matches!(teks(h, header::CONTENT_ENCODING), "" | "gzip") { return None; }
        let tanpa_kueri = h.get(PRERENDER).is_some_and(|v| v == "1") && !matches!(t.ragam, Ragam::Gambar(_));
        let a = tajuk::aturan(h);
        // Susunan rute sama selama build-nya sama.
        let pohon = k.status == StatusCode::OK && matches!(&t.ragam, Ragam::Rsc { segmen: Some(s), .. } if s == "/_tree");
        match a.segar.filter(|s| *s > 0 && !a.larang && matches!(k.status.as_u16(), 200 | 301 | 308 | 404 | 410)) {
            Some(mut segar) => {
                // Klien Next sendiri menganggap data RSC segar selama ini, jadi server tidak perlu lebih rajin.
                if tanpa_kueri && matches!(t.ragam, Ragam::Rsc { .. }) { segar = segar.max(teks(h, "x-nextjs-stale-time").parse().unwrap_or(0).min(JAM)); }
                if h.get(CACHE_NEXT).is_some_and(|v| v == "STALE") { segar = 0; }
                if pohon && tanpa_kueri { segar = SETAHUN; }
                Some(Umur { segar, basi: a.basi, tanpa_kueri })
            }
            None => t.paksa.filter(|_| k.status == StatusCode::OK).map(|p| {
                // Prefetch halaman dinamis berhenti di batas loading, jadi isinya hanya kerangka dan bukan data halamannya.
                let kerangka = matches!(&t.ragam, Ragam::Rsc { prefetch: Some(v), segmen: None, .. } if v == "1");
                let (segar, basi) = if pohon { (SETAHUN, 0) } else if kerangka { (p.segar.max(JAM), HARI) } else { (p.segar, p.basi) };
                Umur { segar, basi, tanpa_kueri: p.tanpa_kueri || tanpa_kueri }
            }),
        }
    }

    fn sajikan(&self, i: &Rc<Isi>, cache: &'static str, dari: &'static str, t: &HeaderMap) -> Response<Badan> {
        let mut j = Response::new(Badan::kosong());
        *j.status_mut() = StatusCode::from_u16(i.status).unwrap_or(StatusCode::OK);
        let h = j.headers_mut();
        h.reserve(i.tajuk.len() + 3);
        for (n, v) in i.tajuk.iter().filter(|(n, _)| *n != RAGU) { h.append(n.clone(), v.clone()); }
        if h.contains_key(CACHE_NEXT) { h.insert(CACHE_NEXT, HeaderValue::from_static(cache)); }
        h.insert(DARI, HeaderValue::from_static(dari));
        if !h.contains_key(header::ETAG) { h.insert(header::ETAG, nilai(&format!("W/\"{:x}\"", i.etag))); }
        if i.status == 200 && tajuk::etag_cocok(t, teks(h, header::ETAG)) {
            h.remove(header::CONTENT_TYPE);
            *j.status_mut() = StatusCode::NOT_MODIFIED;
            return j;
        }
        if i.gzip && !tajuk::terima_gzip(t) {
            match padat::gunzip(&i.badan, BATAS_ISI as u64 * 2) { Some(b) => *j.body_mut() = Badan::isi(b), None => return repot() }
        } else {
            if i.gzip { h.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip")); }
            *j.body_mut() = Badan::isi(i.badan.clone());
        }
        j
    }

    /// Jawaban yang tidak disimpan. Node tidak lagi memadatkan, jadi dipadatkan di sini sambil mengalir.
    fn alirkan(&self, j: Response<Badan>, t: &HeaderMap, cara: &Method) -> Response<Badan> {
        let (mut k, b) = j.into_parts();
        k.headers.entry(DARI).or_insert(HeaderValue::from_static("node"));
        let kecil = teks(&k.headers, header::CONTENT_LENGTH).parse::<u64>().is_ok_and(|n| n < 1024);
        let bisa = padat::layak(teks(&k.headers, header::CONTENT_TYPE)) && !k.headers.contains_key(header::CONTENT_ENCODING) && !k.headers.contains_key(header::CONTENT_RANGE);
        if !bisa || k.status.is_informational() || matches!(k.status.as_u16(), 204 | 304) { return Response::from_parts(k, b); }
        tajuk::tambah_vary(&mut k.headers);
        if kecil || *cara == Method::HEAD || !tajuk::terima_gzip(t) { return Response::from_parts(k, b); }
        k.headers.remove(header::CONTENT_LENGTH);
        k.headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        // ETag kuat berlaku untuk byte yang persis sama, padahal isinya baru saja dipadatkan
        if let Some(e) = k.headers.get(header::ETAG).and_then(|v| v.to_str().ok()).filter(|e| !e.starts_with("W/")).map(|e| nilai(&format!("W/{e}"))) { k.headers.insert(header::ETAG, e); }
        Response::from_parts(k, b.padatkan())
    }

    async fn ke_node(self: &Rc<Self>, p: Request<Incoming>) -> Response<Badan> {
        tambah(&self.angka.lewat, 1);
        let siapa = kunci::peminta(p.headers());
        if siapa == Peminta::Perayap && !self.laju.giliran(&self.tutup).await { tambah(&self.angka.ditolak, 1); return nanti(); }
        let (mut k, sisa) = p.into_parts();
        let (asli, cara, jalur) = (k.headers.clone(), k.method.clone(), k.uri.path().to_owned());
        tajuk::buang_hop(&mut k.headers);
        k.headers.remove(header::ACCEPT_ENCODING);
        k.version = Version::HTTP_11;
        if let Some(x) = k.uri.path_and_query().cloned() { k.uri = Uri::from(x); }
        match self.mesin.minta(Request::from_parts(k, Badan::kiriman(sisa)), siapa != Peminta::Orang).await {
            Ok((j, jaga)) => {
                let (mut k, sisa) = j.into_parts();
                k.headers.remove(RAGU);
                tajuk::buang_hop(&mut k.headers);
                self.alirkan(Response::from_parts(k, dijaga(None, sisa, jaga)), &asli, &cara)
            }
            Err(e) => { tambah(&self.angka.gagal, 1); eprintln!("{jalur}: {e}"); repot() }
        }
    }

    async fn ke_asal(&self, asal: &Asal, p: Request<Incoming>) -> Response<Badan> {
        tambah(&self.angka.asal, 1);
        let (mut k, sisa) = p.into_parts();
        let ip = k.headers.get("cf-connecting-ip").cloned();
        tajuk::buang_hop(&mut k.headers);
        let buang: Vec<HeaderName> = k.headers.keys().filter(|n| { let n = n.as_str(); n.starts_with("cf-") || n.starts_with("x-forwarded-") || matches!(n, "cdn-loop" | "x-real-ip" | "forwarded") }).cloned().collect();
        for n in buang { k.headers.remove(n); }
        k.headers.insert(header::HOST, nilai(&asal.host()));
        if let Some(ip) = ip { k.headers.insert("x-forwarded-for", ip); }
        k.version = Version::HTTP_11;
        if let Some(x) = k.uri.path_and_query().cloned() { k.uri = Uri::from(x); }
        let jalur = k.uri.path().to_owned();
        match self.terus.minta(asal, Request::from_parts(k, Badan::kiriman(sisa))).await {
            Ok(j) => {
                let (mut k, b) = j.into_parts();
                tajuk::buang_hop(&mut k.headers);
                k.version = Version::HTTP_11;
                k.headers.insert(DARI, HeaderValue::from_static("asal"));
                let awalan = format!("{}://{}", if asal.tls { "https" } else { "http" }, asal.host());
                if let Some(x) = teks(&k.headers, header::LOCATION).strip_prefix(&awalan).filter(|x| x.starts_with('/')).map(nilai) { k.headers.insert(header::LOCATION, x); }
                Response::from_parts(k, b)
            }
            Err(e) => { tambah(&self.angka.gagal, 1); eprintln!("server asal {jalur}: {e}"); polos(StatusCode::BAD_GATEWAY, "application/json", "{\"error\":\"server asal tidak menjawab\"}") }
        }
    }

    /// Berkas unggahan di penyimpanan lain (S3 dan sejenisnya). Tajuk pembaca tidak ikut dikirim, dan pesan galatnya tidak ikut disampaikan.
    async fn ke_gudang(&self, x: &Terusan, p: Request<Incoming>) -> Response<Badan> {
        tambah(&self.angka.asal, 1);
        let (cara, t) = (p.method().clone(), p.headers());
        let mut h = HeaderMap::new();
        h.insert(header::HOST, nilai(&x.asal.host()));
        h.insert(header::USER_AGENT, HeaderValue::from_static("azzuranext"));
        for n in [header::ACCEPT, header::RANGE, header::IF_RANGE, header::IF_NONE_MATCH, header::IF_MODIFIED_SINCE] { if let Some(v) = t.get(&n) { h.insert(n, v.clone()); } }
        let sisa = &p.uri().path()[x.awalan.len()..];
        let aman = jalur::buka_persen(sisa).is_some_and(|s| !s.contains('\\'));
        let Some(uri) = format!("{}{sisa}", x.ganti.as_deref().unwrap_or("/")).parse::<Uri>().ok().filter(|_| aman) else { return polos(StatusCode::NOT_FOUND, "text/plain; charset=utf-8", "Not Found") };
        let mut q = Request::new(Badan::kosong());
        (*q.method_mut(), *q.uri_mut(), *q.headers_mut()) = (cara, uri, h);
        match self.terus.minta(&x.asal, q).await {
            Ok(j) if matches!(j.status().as_u16(), 200 | 206 | 304 | 416) => {
                let (k, b) = j.into_parts();
                let mut j = Response::new(b);
                *j.status_mut() = k.status;
                let h = j.headers_mut();
                for n in [header::CONTENT_TYPE, header::CONTENT_LENGTH, header::CONTENT_RANGE, header::CONTENT_ENCODING, header::ACCEPT_RANGES, header::ETAG, header::LAST_MODIFIED] { if let Some(v) = k.headers.get(&n) { h.insert(n, v.clone()); } }
                // berkas unggahan bernama tetap dan isinya tidak pernah diganti
                h.insert(header::CACHE_CONTROL, HeaderValue::from_static(if k.status == StatusCode::RANGE_NOT_SATISFIABLE { "no-store" } else { "public, max-age=31536000, immutable" }));
                h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
                h.insert(DARI, HeaderValue::from_static("asal"));
                j
            }
            Ok(j) if j.status().is_server_error() => { tambah(&self.angka.gagal, 1); polos(StatusCode::BAD_GATEWAY, "text/plain; charset=utf-8", "server asal tidak menjawab") }
            Ok(_) => polos(StatusCode::NOT_FOUND, "text/plain; charset=utf-8", "Not Found"),
            Err(e) => { tambah(&self.angka.gagal, 1); eprintln!("server asal {}: {e}", x.asal.nama); polos(StatusCode::BAD_GATEWAY, "text/plain; charset=utf-8", "server asal tidak menjawab") }
        }
    }

    async fn statis(self: &Rc<Self>, j: &str, t: &HeaderMap) -> Option<Response<Badan>> {
        let nama = jalur::buka_persen(j)?;
        let b = self.berkas.get(&nama)?;
        let (etag, jenis) = (format!("W/\"{:x}-{:x}\"", b.besar, b.ubah), berkas::jenis(&nama));
        let ubah = UNIX_EPOCH + Duration::from_secs(b.ubah / 1000);
        let mut r = Response::new(Badan::kosong());
        let h = r.headers_mut();
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static(if b.abadi { "public, max-age=31536000, immutable" } else { "public, max-age=0" }));
        h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
        h.insert(header::LAST_MODIFIED, nilai(&httpdate::fmt_http_date(ubah)));
        h.insert(header::ETAG, nilai(&etag));
        h.insert(DARI, HeaderValue::from_static("berkas"));
        let teks_padat = padat::layak(jenis);
        if teks_padat { h.insert(header::VARY, HeaderValue::from_static("Accept-Encoding")); }
        let sama = if t.contains_key(header::IF_NONE_MATCH) { tajuk::etag_cocok(t, &etag) } else { httpdate::parse_http_date(teks(t, header::IF_MODIFIED_SINCE)).is_ok_and(|x| x >= ubah) };
        if sama { *r.status_mut() = StatusCode::NOT_MODIFIED; return Some(r); }
        h.insert(header::CONTENT_TYPE, HeaderValue::from_static(jenis));
        let p = berkas::letak(&self.atur, &nama, b.abadi);
        if teks_padat && (1024..4 << 20).contains(&b.besar) && !t.contains_key(header::RANGE) && tajuk::terima_gzip(t) {
            // dipadatkan sekali seumur build, setelah itu tinggal dibaca
            let k = { let teks = format!("S|{nama}|{etag}"); Kunci { sidik: kunci::sidik(teks.as_bytes()), teks } };
            let isi = match self.simpanan.ambil(&k).await {
                Some(x) => x.isi.badan.clone(),
                None => {
                    let g = spawn_blocking(move || std::fs::read(p).map(|b| padat::gzip(&b, 9))).await.ok()?.ok()?;
                    self.simpanan.taruh(&k, Isi { status: 200, tajuk: vec![], badan: g.into(), gzip: true, tanpa_kueri: true, waktu: kini(), segar: SETAHUN, basi: SETAHUN, etag: 0 }).badan.clone()
                }
            };
            h.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
            h.remove(header::ACCEPT_RANGES);
            *r.body_mut() = Badan::isi(isi);
            return Some(r);
        }
        let (mulai, panjang) = match berkas::rentang(t.get(header::RANGE).and_then(|v| v.to_str().ok()), b.besar) {
            Ok(None) => (0, b.besar),
            Ok(Some((x, y))) => {
                *r.status_mut() = StatusCode::PARTIAL_CONTENT;
                r.headers_mut().insert(header::CONTENT_RANGE, nilai(&format!("bytes {x}-{y}/{}", b.besar)));
                (x, y - x + 1)
            }
            Err(()) => {
                *r.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
                r.headers_mut().insert(header::CONTENT_RANGE, nilai(&format!("bytes */{}", b.besar)));
                r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                return Some(r);
            }
        };
        if panjang > 0 { *r.body_mut() = berkas::alirkan(p, mulai, panjang); }
        Some(r)
    }

    fn segarkan(self: &Rc<Self>, t: Tugas, sidik: u128) {
        if !self.simpanan.antrekan(sidik) { return; }
        if self.mesin.menunggu.get() >= ANTRE_MAKS { self.simpanan.batal_antre(sidik, 0); return; }
        self.mesin.menunggu.set(self.mesin.menunggu.get() + 1);
        self.antre.borrow_mut().push_back(t);
        self.ada_tugas.notify_one();
    }
    /// Menyusun ulang halaman basi satu per satu. Yang sumbernya ternyata belum berubah dicoret dulu.
    /// Node yang sedang tidur tidak dibangunkan demi satu halaman: ditunggu sebentar supaya terkumpul.
    async fn penyegar(self: Rc<Self>) {
        let (mut perlu, mut mulai) = (VecDeque::<(Tugas, u128)>::new(), Instant::now());
        let beres = || self.mesin.menunggu.set(self.mesin.menunggu.get().saturating_sub(1));
        loop {
            loop {
                let Some(t) = self.antre.borrow_mut().pop_front() else { break };
                match self.cari(&t).await {
                    Some((x, s)) if !x.usang && !x.hangus && self.masih_berlaku(x.waktu).await => { tambah(&self.angka.terpantau, 1); self.simpanan.batal_antre(s, 0); beres(); }
                    x => { if perlu.is_empty() { mulai = Instant::now(); } let s = x.map_or(t.penuh.sidik, |x| x.1); perlu.push_back((t, s)); }
                }
            }
            if perlu.is_empty() { self.ada_tugas.notified().await; continue; }
            if !self.mesin.siap() && mulai.elapsed().as_secs() < self.atur.tunda && perlu.len() < 8 { let _ = timeout(Duration::from_secs(1), self.ada_tugas.notified()).await; continue; }
            let Some((t, sidik)) = perlu.pop_front() else { continue };
            match self.kerjakan(&t, None, true).await {
                Hasil::Ada(..) => { tambah(&self.angka.disegarkan, 1); self.simpanan.batal_antre(sidik, 0); }
                // halaman sudah dihapus atau tidak lagi boleh disimpan
                Hasil::Lewat(j) if !sesaat(j.status()) => self.simpanan.hapus(sidik),
                // Node atau server data sedang bermasalah: pertahankan yang lama
                Hasil::Lewat(_) | Hasil::Gagal(_) => self.simpanan.batal_antre(sidik, COBA_LAGI),
            }
            beres();
        }
    }
}

#[cfg(test)]
mod uji {
    use super::*;
    #[test]
    fn alamat_yang_boleh_menyegarkan() {
        let t = |isi: &[(&'static str, &str)]| { let mut h = HeaderMap::new(); for (k, v) in isi { h.append(*k, HeaderValue::from_str(v).unwrap()); } alamat_wajar(&h) };
        for x in [&[("host", "contoh.id")][..], &[("host", "[::1]:3000"), ("x-forwarded-proto", "https")], &[("host", "a.id"), ("x-forwarded-host", "b.id, c.id")]] { assert!(t(x), "{x:?}"); }
        let panjang = "a".repeat(2000);
        for x in [&[][..], &[("host", "")], &[("host", "a b")], &[("host", "a.id"), ("host", "b.id")], &[("host", &panjang)], &[("host", "a.id"), ("x-forwarded-host", &panjang)], &[("host", "a.id"), ("x-forwarded-host", "a/?x")]] { assert!(!t(x)); }
    }
    #[test]
    fn perayap_yang_antre_dilepas_saat_ditutup() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let (l, tutup, mulai) = (Laju::baru(6), watch::Sender::new(false), Instant::now());
            assert!(l.giliran(&tutup).await, "yang pertama tidak menunggu");
            let ((), kedua) = tokio::join!(async { tokio::time::sleep(Duration::from_millis(50)).await; tutup.send_replace(true); }, l.giliran(&tutup));
            assert!(!kedua && mulai.elapsed() < Duration::from_secs(5));
            assert!(!l.giliran(&tutup).await, "yang datang belakangan juga tidak menunggu");
        });
    }
    #[test]
    fn jenis_jawaban() {
        for s in [500, 503, 429, 431] { assert!(sesaat(StatusCode::from_u16(s).unwrap()), "{s}"); }
        for s in [200, 308, 400, 401, 403, 404, 410, 422] { assert!(!sesaat(StatusCode::from_u16(s).unwrap()), "{s}"); }
        let isi = |status, j| Isi { status, tajuk: vec![(header::CONTENT_TYPE, HeaderValue::from_static(j))], badan: Bytes::new(), gzip: false, tanpa_kueri: false, waktu: 0, segar: 0, basi: 0, etag: 0 };
        for j in ["application/xml", "application/rss+xml; charset=utf-8", "text/plain; charset=utf-8", "application/json", "text/calendar"] { assert!(umpan(&isi(200, j)) && !umpan(&isi(404, j)), "{j}"); }
        for j in ["text/html; charset=utf-8", "application/xhtml+xml", "image/svg+xml", "text/x-component"] { assert!(!umpan(&isi(200, j)), "{j}"); }
    }
}
