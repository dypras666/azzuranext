//! Simpanan jawaban di disk. Isinya sudah padat, jadi menjawab cukup membaca satu berkas (biasanya dari page cache kernel).
//! Supaya microSD awet, halaman yang sering disegarkan ditahan di RAM dan ditulis paling sering 15 menit sekali.
use crate::{kunci::Kunci, tajuk::RAGU};
use bytes::Bytes;
use hyper::header::{HeaderName, HeaderValue};
use std::{cell::{Cell, RefCell}, collections::{HashMap, HashSet}, fs, io::{self, Read, Write}, path::{Path, PathBuf}, rc::Rc, time::{Duration, SystemTime, UNIX_EPOCH}};
use tokio::{sync::Semaphore, task::{spawn_blocking, spawn_local}};

const TUNDA_TULIS: u32 = 900;
const JAM: u32 = 3600;
/// Umur terpanjang jawaban dari build sebelumnya.
const SEBULAN: u32 = 30 * 24 * JAM;
const BATAS_PANAS: usize = 6 << 20;
const TANDA: &[u8; 4] = b"AZN1";

pub fn kini() -> u32 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as u32) }

#[derive(Clone, Debug, PartialEq)]
pub struct Isi {
    pub status: u16,
    pub tajuk: Vec<(HeaderName, HeaderValue)>,
    pub badan: Bytes,
    pub gzip: bool,
    /// Halaman yang disusun tanpa melihat kueri, jadi `/?utm_source=x` boleh dijawab dengan salinan `/`.
    pub tanpa_kueri: bool,
    pub waktu: u32,
    pub segar: u32,
    pub basi: u32,
    /// Sidik isi sebelum dipadatkan, dipakai sebagai ETag dan untuk mengenali isi yang tidak berubah.
    pub etag: u64,
}

impl Isi {
    /// Disusun selagi server data gagal, jadi hanya dipakai sebentar.
    pub fn ragu(&self) -> bool { self.tajuk.iter().any(|(n, _)| *n == RAGU) }
}

/// Dimiliki setiap berkas, jadi dibuat sekecil mungkin: simpanan bisa berisi ratusan ribu berkas. Karena itu pula kuncinya cukup
/// 64 bit pertama sidiknya. Kalau sampai kembar, isi yang salah tetap ditolak karena kunci lengkapnya tertulis di berkas.
#[derive(Default)]
struct Catatan { waktu: u32, pakai: u32, tulis: u32, ukuran: u32 }
/// Hanya dimiliki yang sedang disegarkan. `antre`: belum boleh disegarkan lagi sebelum waktu ini. `ragu`: kapan penyegarannya pertama kali menghasilkan isi yang meragukan.
#[derive(Default)]
struct Sibuk { antre: u32, ragu: u32 }
fn nomor(s: u128) -> u64 { (s >> 64) as u64 }
/// Hasil pencarian. `waktu` bisa lebih baru daripada yang tertulis di berkas kalau isinya ternyata tidak berubah.
/// `usang`: pemilik meminta simpanan lama disusun ulang. `hangus`: aplikasi sudah mengubah isinya, jadi hanya boleh dipakai kalau darurat.
pub struct Temu { pub isi: Rc<Isi>, pub waktu: u32, pub usang: bool, pub hangus: bool }

pub struct Simpanan {
    dir: PathBuf,
    /// Jawaban dari build-build sebelumnya, dan apakah isinya sudah siap dipakai.
    lama: PathBuf,
    ada_lama: Cell<bool>,
    batas: u64,
    indeks: RefCell<HashMap<u64, Catatan>>,
    sibuk: RefCell<HashMap<u64, Sibuk>>,
    panas: RefCell<HashMap<u64, (Kunci, Rc<Isi>)>>,
    besar_panas: Cell<usize>,
    total: Cell<u64>,
    lengkap: Cell<bool>,
    penulis: Semaphore,
    usang_sampai: Cell<u32>,
    hangus_sampai: Cell<u32>,
    keluh: Cell<u32>,
    pub ditulis: Cell<u64>,
}

/// Tempat yang benar-benar terpakai di kartu: berkas sekecil apa pun menghabiskan satu petak 4 KB.
fn petak(n: u64) -> u32 { u32::try_from(n.div_ceil(4096) * 4096).unwrap_or(u32::MAX) }
fn ukuran(teks: &str, i: &Isi) -> u32 { petak((80 + teks.len() + i.badan.len() + i.tajuk.iter().map(|(n, v)| n.as_str().len() + v.len() + 3).sum::<usize>()) as u64) }
fn letak(dir: &Path, s: u128) -> PathBuf { let h = format!("{s:032x}"); dir.join(&h[..2]).join(&h[2..]) }

fn kepala(teks: &str, i: &Isi) -> Vec<u8> {
    let mut k = format!("{teks}\n{} {} {} {} {} {} {:x}\n", i.status, i.waktu, i.segar, i.basi, i.gzip as u8, i.tanpa_kueri as u8, i.etag).into_bytes();
    for (n, v) in &i.tajuk { k.extend_from_slice(n.as_str().as_bytes()); k.extend_from_slice(b": "); k.extend_from_slice(v.as_bytes()); k.push(b'\n'); }
    let mut b = TANDA.to_vec();
    b.extend_from_slice(&(k.len() as u32).to_le_bytes());
    b.extend_from_slice(&(i.badan.len() as u32).to_le_bytes());
    b.extend_from_slice(&k);
    b
}
/// None kalau berkasnya rusak, terpotong, atau milik kunci lain.
fn urai(b: Vec<u8>, teks: &str) -> Option<Isi> {
    let b = Bytes::from(b);
    if b.get(..4)? != TANDA { return None; }
    let angka = |i: usize| -> Option<usize> { Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize) };
    let (nk, nb) = (angka(4)?, angka(8)?);
    if b.len() != 12usize.checked_add(nk)?.checked_add(nb)? { return None; }
    let mut baris = b[12..12 + nk].split(|c| *c == b'\n');
    if baris.next()? != teks.as_bytes() { return None; }
    let n: Vec<&str> = std::str::from_utf8(baris.next()?).ok()?.split(' ').collect();
    let [status, waktu, segar, basi, gzip, tanpa, etag] = n[..] else { return None };
    let mut tajuk = vec![];
    for x in baris.filter(|x| !x.is_empty()) {
        let p = x.windows(2).position(|w| w == b": ")?;
        tajuk.push((HeaderName::from_bytes(&x[..p]).ok()?, HeaderValue::from_bytes(&x[p + 2..]).ok()?));
    }
    Some(Isi { status: status.parse().ok()?, waktu: waktu.parse().ok()?, segar: segar.parse().ok()?, basi: basi.parse().ok()?, gzip: gzip == "1", tanpa_kueri: tanpa == "1", etag: u64::from_str_radix(etag, 16).ok()?, tajuk, badan: b.slice(12 + nk..) })
}

fn buka(p: &Path) -> io::Result<fs::File> {
    // O_NOATIME: membaca simpanan tidak boleh ikut menulis ke microSD
    #[cfg(target_os = "linux")]
    { use std::os::unix::fs::OpenOptionsExt; if let Ok(f) = fs::OpenOptions::new().read(true).custom_flags(libc::O_NOATIME).open(p) { return Ok(f); } }
    fs::File::open(p)
}
fn baca(p: &Path, teks: &str) -> Option<Isi> {
    let mut f = buka(p).ok()?;
    let mut b = Vec::with_capacity(f.metadata().ok()?.len() as usize);
    f.read_to_end(&mut b).ok()?;
    let i = urai(b, teks);
    if i.is_none() { let _ = fs::remove_file(p); }
    i
}
/// Jam berkasnya disetel ke `waktu` penyusunannya. Umur isi dibaca dari sana setelah pelayan dinyalakan ulang, padahal tulisannya bisa tertunda.
fn tulis(p: &Path, kepala: &[u8], badan: &[u8], waktu: u32) -> io::Result<()> {
    let sementara = p.with_extension("tmp");
    let coba = || -> io::Result<()> { let mut f = fs::File::create(&sementara)?; f.write_all(kepala)?; f.write_all(badan)?; let _ = f.set_modified(UNIX_EPOCH + Duration::from_secs(waktu as u64)); Ok(()) };
    if let Err(e) = coba() {
        if e.kind() != io::ErrorKind::NotFound { let _ = fs::remove_file(&sementara); return Err(e); }
        if let Some(d) = p.parent() { fs::create_dir_all(d)?; }
        coba()?;
    }
    // Yang lama dihapus dulu: rename yang menimpa membuat ext4 langsung menulis ke kartu, padahal ini hanya simpanan.
    let _ = fs::remove_file(p);
    fs::rename(&sementara, p)
}

impl Simpanan {
    /// `akar/<build>`: build baru memakai folder baru karena halaman lama merujuk ke berkas JS yang sudah tidak ada.
    /// Yang lama dikumpulkan di `akar/lama`: fotonya masih berlaku, dan halamannya masih cukup untuk perayap.
    pub fn buka(akar: &Path, build: &str, batas: u64) -> io::Result<Rc<Simpanan>> {
        let nama = format!("{:032x}", crate::kunci::sidik(build.as_bytes()))[..12].to_owned();
        let dir = akar.join(&nama);
        fs::create_dir_all(&dir)?;
        let [usang, hangus] = baca_tanda(&dir).map(Cell::new);
        let s = Rc::new(Simpanan { dir: dir.clone(), lama: akar.join("lama"), ada_lama: Cell::new(false), batas, indeks: Default::default(), sibuk: Default::default(), panas: Default::default(), besar_panas: Cell::new(0), total: Cell::new(0), lengkap: Cell::new(false), penulis: Semaphore::new(1), usang_sampai: usang, hangus_sampai: hangus, keluh: Cell::new(0), ditulis: Cell::new(0) });
        let (t, akar) = (s.clone(), akar.to_owned());
        spawn_local(async move {
            let isi = spawn_blocking(move || {
                (kumpulkan_lama(&akar, &nama, batas / 2), pindai(&dir))
            }).await;
            let (hangus, isi) = isi.unwrap_or_default();
            if hangus > t.hangus_sampai.get() { t.hangus_sampai.set(hangus); t.catat_tanda(); }
            t.ada_lama.set(t.lama.is_dir());
            t.indeks.borrow_mut().reserve(isi.len());
            for (k, ukuran, waktu) in isi {
                t.indeks.borrow_mut().entry(k).or_insert_with(|| { t.total.set(t.total.get() + ukuran as u64); Catatan { waktu, pakai: waktu, tulis: waktu, ukuran } });
            }
            t.lengkap.set(true);
            t.rapikan();
        });
        Ok(s)
    }
    pub fn folder(&self) -> &Path { &self.dir }
    pub fn jumlah(&self) -> (usize, u64) { (self.indeks.borrow().len(), self.total.get()) }

    pub async fn ambil(&self, k: &Kunci) -> Option<Temu> {
        if let Some(isi) = self.di_panas(k) { return Some(self.temu(k.sidik, isi)); }
        if self.lengkap.get() && !self.ada(k.sidik) { return None; }
        let (p, teks) = (letak(&self.dir, k.sidik), k.teks.clone());
        match spawn_blocking(move || baca(&p, &teks)).await.ok().flatten() {
            Some(i) => {
                let ukuran = ukuran(&k.teks, &i);
                self.indeks.borrow_mut().entry(nomor(k.sidik)).or_insert_with(|| { self.total.set(self.total.get() + ukuran as u64); Catatan { waktu: i.waktu, tulis: i.waktu, ukuran, ..Default::default() } });
                Some(self.temu(k.sidik, Rc::new(i)))
            }
            // bisa jadi sudah masuk RAM selagi disk dibaca
            None => match self.di_panas(k) {
                Some(isi) => Some(self.temu(k.sidik, isi)),
                None => { self.lupakan(nomor(k.sidik)); None }
            },
        }
    }
    fn di_panas(&self, k: &Kunci) -> Option<Rc<Isi>> { self.panas.borrow().get(&nomor(k.sidik)).filter(|(p, _)| p.sidik == k.sidik).map(|(_, i)| i.clone()) }
    fn ada(&self, s: u128) -> bool { self.indeks.borrow().contains_key(&nomor(s)) }
    /// Halaman dari build sebelumnya. Susunannya bisa sudah berubah, jadi hanya untuk perayap.
    pub async fn halaman_lama(&self, k: &Kunci) -> Option<Rc<Isi>> {
        if !self.ada_lama.get() { return None; }
        let (p, teks) = (letak(&self.lama, k.sidik), k.teks.clone());
        let i = spawn_blocking(move || baca(&p, &teks)).await.ok().flatten()?;
        (i.status == 200 && !i.ragu() && i.waktu > self.hangus_sampai.get().max(kini().saturating_sub(SEBULAN))).then(|| Rc::new(i))
    }
    /// Gambar tidak bergantung pada build, jadi cukup dipindah ke simpanan yang sekarang. true kalau ada.
    pub async fn wariskan(&self, k: &Kunci) -> bool {
        if !self.ada_lama.get() || self.lengkap.get() && self.ada(k.sidik) { return false; }
        let (dari, ke) = (letak(&self.lama, k.sidik), letak(&self.dir, k.sidik));
        let pindah = spawn_blocking(move || -> io::Result<u32> { let n = petak(fs::metadata(&dari)?.len()); if let Some(d) = ke.parent() { fs::create_dir_all(d)?; } fs::rename(&dari, &ke)?; Ok(n) }).await;
        let Ok(Ok(ukuran)) = pindah else { return false };
        self.indeks.borrow_mut().entry(nomor(k.sidik)).or_insert_with(|| { self.total.set(self.total.get() + ukuran as u64); Catatan { ukuran, tulis: 1, ..Default::default() } });
        true
    }
    fn temu(&self, s: u128, isi: Rc<Isi>) -> Temu {
        let mut x = self.indeks.borrow_mut();
        let waktu = match x.get_mut(&nomor(s)) { Some(c) => { c.pakai = kini(); c.waktu.max(isi.waktu) } None => isi.waktu };
        Temu { isi, waktu, usang: waktu <= self.usang_sampai.get(), hangus: waktu <= self.hangus_sampai.get() }
    }
    fn lupakan(&self, n: u64) {
        self.sibuk.borrow_mut().remove(&n);
        if let Some(c) = self.indeks.borrow_mut().remove(&n) { self.total.set(self.total.get().saturating_sub(c.ukuran as u64)); }
    }
    fn sibukkan<T>(&self, s: u128, f: impl FnOnce(&mut Sibuk) -> T) -> Option<T> { self.ada(s).then(|| f(self.sibuk.borrow_mut().entry(nomor(s)).or_default())) }

    /// Menandai alamat sedang menunggu disegarkan. false kalau sudah mengantre atau sedang ditunda.
    pub fn antrekan(&self, s: u128) -> bool { self.sibukkan(s, |c| c.antre <= kini() && { c.antre = u32::MAX; true }).unwrap_or(false) }
    /// Selesai mengantre tanpa isi baru. Boleh diantrekan lagi setelah `tunda` detik.
    pub fn batal_antre(&self, s: u128, tunda: u32) { self.sibukkan(s, |c| c.antre = if tunda > 0 { kini() + tunda } else { 0 }); }
    /// Isi hasil penyegaran sama persis, cukup umurnya yang diperbarui.
    pub fn masih_sama(&self, s: u128) {
        self.sibuk.borrow_mut().remove(&nomor(s));
        if let Some(c) = self.indeks.borrow_mut().get_mut(&nomor(s)) { c.waktu = kini(); }
    }
    /// Baru saja gagal disegarkan, jadi salinan lamanya dipakai dulu.
    pub fn ditunda(&self, s: u128) -> bool { self.sibuk.borrow().get(&nomor(s)).is_some_and(|c| c.antre > kini() && c.antre < u32::MAX) }
    /// Hasil penyegarannya meragukan. true berarti salinan lama dipertahankan, paling lama sejam sejak kejadian pertama:
    /// setelah itu dianggap memang begitu keadaannya, misalnya ada layanan tambahan yang sudah mati.
    pub fn tahan_ragu(&self, s: u128) -> bool { self.sibukkan(s, |c| { if c.ragu == 0 { c.ragu = kini(); } kini().saturating_sub(c.ragu) < JAM }).unwrap_or(false) }
    /// Semua simpanan dianggap basi, jadi disusun ulang begitu diminta lagi.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn basikan(self: &Rc<Self>) { self.usang_sampai.set(kini()); self.catat_tanda(); }
    /// Aplikasi sudah mengubah isinya, jadi simpanan lama tidak boleh lagi disajikan kecuali darurat.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn hanguskan(self: &Rc<Self>) { self.hangus_sampai.set(kini()); self.catat_tanda(); }
    /// Kedua batas itu harus bertahan setelah pelayan dinyalakan ulang, karena halaman lamanya pun masih ada di disk.
    fn catat_tanda(self: &Rc<Self>) {
        let t = self.clone();
        spawn_local(async move {
            let _satu = t.penulis.acquire().await;
            let (p, isi) = (t.dir.join("tanda"), format!("{} {}", t.usang_sampai.get(), t.hangus_sampai.get()));
            let _ = spawn_blocking(move || fs::write(p, isi)).await;
        });
    }
    /// Menulis versi yang ditahan di RAM kalau tulisan terakhirnya sudah lewat 15 menit. Dipanggil berkala.
    pub fn lunasi(self: &Rc<Self>) {
        let t = kini();
        let siap: Vec<u64> = { let x = self.indeks.borrow(); self.panas.borrow().keys().filter(|s| x.get(s).is_none_or(|c| t.saturating_sub(c.tulis) >= TUNDA_TULIS)).copied().collect() };
        for s in siap { if let Some(c) = self.indeks.borrow_mut().get_mut(&s) { c.tulis = t; } self.tuliskan(s); }
    }

    pub fn taruh(self: &Rc<Self>, k: &Kunci, isi: Isi) -> Rc<Isi> {
        let isi = Rc::new(isi);
        let ukuran = ukuran(&k.teks, &isi);
        let tahan = {
            let mut x = self.indeks.borrow_mut();
            let c = x.entry(nomor(k.sidik)).or_default();
            self.total.set((self.total.get() + ukuran as u64).saturating_sub(c.ukuran as u64));
            (c.waktu, c.pakai, c.ukuran) = (isi.waktu, isi.waktu, ukuran);
            let tahan = c.tulis > 0 && isi.waktu.saturating_sub(c.tulis) < TUNDA_TULIS;
            if !tahan { c.tulis = isi.waktu; }
            tahan
        };
        let n = nomor(k.sidik);
        self.sibuk.borrow_mut().remove(&n);
        self.keluar_panas(n);
        // Selama belum tertulis, isinya tetap di RAM supaya permintaan berikutnya tidak perlu menyusun lagi.
        self.besar_panas.set(self.besar_panas.get() + isi.badan.len());
        self.panas.borrow_mut().insert(n, (k.clone(), isi.clone()));
        if !tahan { self.tuliskan(n); }
        while self.besar_panas.get() > BATAS_PANAS {
            let tertua = { let x = self.indeks.borrow(); self.panas.borrow().keys().filter(|s| **s != n).min_by_key(|s| x.get(s).map_or(0, |c| c.pakai)).copied() };
            let Some(s) = tertua else { break };
            if let Some(c) = self.indeks.borrow_mut().get_mut(&s) { c.tulis = kini(); }
            self.tuliskan(s);
            self.keluar_panas(s);
        }
        self.rapikan();
        isi
    }
    pub fn hapus(self: &Rc<Self>, s: u128) {
        self.lupakan(nomor(s));
        self.keluar_panas(nomor(s));
        let (t, p) = (self.clone(), letak(&self.dir, s));
        // ikut antrean penulis, supaya tulisan yang sudah antre tidak menghidupkannya lagi
        spawn_local(async move { let _satu = t.penulis.acquire().await; let _ = spawn_blocking(move || fs::remove_file(p)).await; });
    }
    fn keluar_panas(&self, n: u64) { if let Some((_, i)) = self.panas.borrow_mut().remove(&n) { self.besar_panas.set(self.besar_panas.get().saturating_sub(i.badan.len())); } }

    fn tuliskan(self: &Rc<Self>, s: u64) {
        let Some((Kunci { teks, sidik }, isi)) = self.panas.borrow().get(&s).cloned() else { return };
        let (t, p) = (self.clone(), letak(&self.dir, sidik));
        spawn_local(async move {
            let _satu = t.penulis.acquire().await;
            let (k, b) = (kepala(&teks, &isi), isi.badan.clone());
            let (n, waktu) = ((k.len() + b.len()) as u64, isi.waktu);
            match spawn_blocking(move || tulis(&p, &k, &b, waktu)).await {
                Ok(Ok(())) => t.ditulis.set(t.ditulis.get() + n),
                Ok(Err(e)) => {
                    // disk penuh bisa membuat setiap tulisan gagal, jadi dicatat paling sering semenit sekali
                    if kini() >= t.keluh.get() {
                        t.keluh.set(kini() + 60);
                        eprintln!("simpanan tidak bisa ditulis: {e}");
                        if e.kind() == io::ErrorKind::StorageFull && t.lengkap.get() { t.susutkan(t.total.get() / 10 * 9); }
                    }
                    // Isinya tetap di RAM dan dicoba lagi nanti. Kalau sudah telanjur keluar dari RAM, salinan lama di disk yang berlaku, dengan umurnya sendiri.
                    if !t.panas.borrow().contains_key(&s) && let Some(c) = t.indeks.borrow_mut().get_mut(&s) { c.waktu = 0; }
                    return;
                }
                Err(_) => {}
            }
            // yang di RAM dilepas, kecuali sudah diganti versi yang lebih baru
            let sama = t.panas.borrow().get(&s).is_some_and(|(_, i)| Rc::ptr_eq(i, &isi));
            if sama { t.keluar_panas(s); }
        });
    }
    fn rapikan(self: &Rc<Self>) { if self.lengkap.get() && self.total.get() > self.batas { self.susutkan(self.batas / 10 * 9); } }
    /// Membuang yang paling lama tidak dipakai sampai simpanan tinggal sebesar `sisa`.
    fn susutkan(self: &Rc<Self>, sisa: u64) {
        let mut semua: Vec<_> = self.indeks.borrow().iter().map(|(k, c)| (c.pakai, *k)).collect();
        semua.sort_unstable();
        let mut buang = HashSet::new();
        for (_, n) in semua {
            if self.total.get() <= sisa { break; }
            self.lupakan(n);
            self.keluar_panas(n);
            buang.insert(n);
        }
        let (t, dir) = (self.clone(), self.dir.clone());
        spawn_local(async move { let _satu = t.penulis.acquire().await; let _ = spawn_blocking(move || singkirkan(&dir, &buang)).await; });
    }
}

/// Memindahkan simpanan build lain ke folder `lama`, lalu membuang yang terlalu tua dan yang melebihi `batas`.
/// Hasilnya tanda hangus terakhir di sana, supaya yang sudah hangus tidak hidup lagi.
fn kumpulkan_lama(akar: &Path, nama: &str, batas: u64) -> u32 {
    let (lama, mut ada, mut hangus) = (akar.join("lama"), false, 0);
    for e in fs::read_dir(akar).into_iter().flatten().flatten() {
        // hanya folder simpanan build lama, yang namanya 12 huruf heksadesimal
        let n = e.file_name().to_string_lossy().into_owned();
        if n == nama || n.len() != 12 || !n.bytes().all(|c| c.is_ascii_hexdigit()) { continue; }
        hangus = hangus.max(baca_tanda(&e.path())[1]);
        for a in fs::read_dir(e.path()).into_iter().flatten().flatten().filter(|a| a.file_name().len() == 2) {
            let ke = lama.join(a.file_name());
            if fs::create_dir_all(&ke).is_err() { break; }
            for b in fs::read_dir(a.path()).into_iter().flatten().flatten() { let _ = fs::rename(b.path(), ke.join(b.file_name())); }
        }
        let _ = fs::remove_dir_all(e.path());
        ada = true;
    }
    if !ada { return 0; }
    let (mut isi, mut total, mut buang) = (pindai(&lama), 0, HashSet::new());
    isi.sort_unstable_by_key(|x| std::cmp::Reverse(x.2));
    for (k, ukuran, waktu) in isi {
        total += ukuran as u64;
        if total > batas || kini().saturating_sub(waktu) > SEBULAN { buang.insert(k); }
    }
    singkirkan(&lama, &buang);
    hangus
}
/// Isi berkas `tanda`: batas usang dan batas hangus.
fn baca_tanda(dir: &Path) -> [u32; 2] {
    let t = fs::read_to_string(dir.join("tanda")).unwrap_or_default();
    let mut n = t.split(' ').map(|n| n.parse().unwrap_or(0));
    [n.next().unwrap_or(0), n.next().unwrap_or(0)]
}

/// Semua berkas di satu folder simpanan berikut nomornya. None untuk sisa tulisan yang terputus.
fn telusuri(dir: &Path, mut f: impl FnMut(Option<u64>, fs::DirEntry)) {
    for a in fs::read_dir(dir).into_iter().flatten().flatten() {
        let depan = a.file_name().to_string_lossy().into_owned();
        // folder lain, seperti `kode`, bukan milik simpanan
        if depan.len() != 2 { continue; }
        for b in fs::read_dir(a.path()).into_iter().flatten().flatten() {
            let nama = format!("{depan}{}", b.file_name().to_string_lossy());
            f(u128::from_str_radix(&nama, 16).ok().filter(|_| nama.len() == 32).map(nomor), b);
        }
    }
}
fn pindai(dir: &Path) -> Vec<(u64, u32, u32)> {
    let mut h = vec![];
    telusuri(dir, |k, b| match (k, b.metadata()) {
        (Some(k), Ok(m)) => h.push((k, petak(m.len()), m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as u32))),
        _ => { let _ = fs::remove_file(b.path()); }
    });
    h
}
fn singkirkan(dir: &Path, buang: &HashSet<u64>) {
    if !buang.is_empty() { telusuri(dir, |k, b| if k.is_some_and(|k| buang.contains(&k)) { let _ = fs::remove_file(b.path()); }); }
}

#[cfg(test)]
mod uji {
    use super::*;
    use crate::kunci::Ragam;
    fn contoh(isi: &str, waktu: u32) -> Isi { Isi { status: 200, tajuk: vec![(HeaderName::from_static("content-type"), HeaderValue::from_static("text/html; charset=utf-8")), (HeaderName::from_static("link"), HeaderValue::from_static("</a: b>; rel=preload"))], badan: Bytes::from(isi.to_owned()), gzip: false, tanpa_kueri: true, waktu, segar: 60, basi: 100, etag: 0xabc } }
    fn folder(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("azzuranext-uji-{}-{n}", std::process::id())); let _ = fs::remove_dir_all(&d); d }
    fn k(j: &str) -> Kunci { Kunci::baru(j, None, &Ragam::Halaman, "") }
    fn jalankan<F: Future>(f: F) -> F::Output { tokio::task::LocalSet::new().block_on(&tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap(), f) }
    async fn sampai(mut f: impl FnMut() -> bool) { for _ in 0..4000 { if f() { return; } tokio::time::sleep(std::time::Duration::from_millis(5)).await; } panic!("terlalu lama") }

    #[test]
    fn berkas_bolak_balik() {
        let i = contoh("halo", 5);
        let mut b = kepala("H|/a/", &i); b.extend_from_slice(&i.badan);
        assert_eq!(urai(b.clone(), "H|/a/"), Some(i));
        assert_eq!(urai(b.clone(), "H|/b/"), None, "kunci lain");
        for n in [0, 3, 11, 20, b.len() - 1] { assert_eq!(urai(b[..n].to_vec(), "H|/a/"), None, "terpotong di {n}"); }
        b.push(0);
        assert_eq!(urai(b, "H|/a/"), None, "kelebihan");
    }
    #[test]
    fn simpan_ambil_dan_muat_ulang() {
        let d = folder("muat");
        jalankan(async {
            let s = Simpanan::buka(&d, "build-1", 1 << 20).unwrap();
            sampai(|| s.lengkap.get()).await;
            assert!(s.ambil(&k("/a/")).await.is_none());
            s.taruh(&k("/a/"), contoh("satu", kini()));
            assert_eq!(s.ambil(&k("/a/")).await.unwrap().isi.badan, "satu");
            sampai(|| s.panas.borrow().is_empty()).await;
            assert_eq!(s.ambil(&k("/a/")).await.unwrap().isi.badan, "satu", "dari disk");
            // penyegaran dalam 15 menit ditahan di RAM, tidak ditulis lagi
            let n = s.ditulis.get();
            s.taruh(&k("/a/"), contoh("dua", kini()));
            tokio::time::sleep(std::time::Duration::from_millis(40)).await;
            assert_eq!((s.ambil(&k("/a/")).await.unwrap().isi.badan.clone(), s.ditulis.get()), (Bytes::from("dua"), n));
            assert!(s.antrekan(k("/a/").sidik) && !s.antrekan(k("/a/").sidik) && !s.antrekan(k("/x/").sidik));
            s.masih_sama(k("/a/").sidik);
            assert!(s.antrekan(k("/a/").sidik));
            assert!(!s.ditunda(k("/a/").sidik), "mengantre bukan ditunda");
            s.batal_antre(k("/a/").sidik, 60);
            assert!(s.ditunda(k("/a/").sidik) && !s.antrekan(k("/a/").sidik), "ditunda semenit");
            s.batal_antre(k("/a/").sidik, 0);
            assert!(s.antrekan(k("/a/").sidik));
            assert!(s.tahan_ragu(k("/a/").sidik) && s.tahan_ragu(k("/a/").sidik) && !s.tahan_ragu(k("/x/").sidik));
            s.sibuk.borrow_mut().get_mut(&nomor(k("/a/").sidik)).unwrap().ragu -= JAM;
            assert!(!s.tahan_ragu(k("/a/").sidik), "lewat sejam diterima apa adanya");
            fs::create_dir(s.folder().join("kode")).unwrap();
            fs::write(s.folder().join("kode/x"), "x").unwrap();
            s.hanguskan();
            sampai(|| fs::read_to_string(s.folder().join("tanda")).is_ok_and(|x| x.len() > 5)).await;
        });
        jalankan(async {
            let s = Simpanan::buka(&d, "build-1", 1 << 20).unwrap();
            let x = s.ambil(&k("/a/")).await.unwrap();
            assert_eq!(x.isi.badan, "satu", "sebelum pemindaian selesai pun ketemu");
            assert!(x.hangus && !x.usang, "tanda hangus bertahan setelah dinyalakan ulang");
            sampai(|| s.lengkap.get()).await;
            assert_eq!(s.jumlah().0, 1);
            assert!(s.folder().join("kode/x").exists(), "folder lain tidak disentuh");
        });
        jalankan(async {
            let s = Simpanan::buka(&d, "build-2", 1 << 20).unwrap();
            sampai(|| s.lengkap.get()).await;
            assert!(s.ambil(&k("/a/")).await.is_none(), "build baru mulai dari kosong");
            assert!(s.halaman_lama(&k("/a/")).await.is_none(), "yang sudah hangus tidak hidup lagi");
            assert_eq!(fs::read_dir(&d).unwrap().filter(|e| e.as_ref().unwrap().file_name() != "lama").count(), 1, "folder build lama dibuang");
        });
        let _ = fs::remove_dir_all(&d);
    }
    #[test]
    fn build_baru_memakai_yang_masih_berlaku() {
        let (d, g) = (folder("lama"), Kunci::baru("/_next/image/", Some("url=a"), &Ragam::Gambar("image/webp".into()), ""));
        for (n, build) in ["b1", "b2", "b3"].into_iter().enumerate() {
            jalankan(async {
                let s = Simpanan::buka(&d, build, 1 << 20).unwrap();
                sampai(|| s.lengkap.get()).await;
                let umum = k("/a/");
                match n {
                    0 => { s.taruh(&umum, contoh("artikel", kini())); s.taruh(&k("/tua/"), contoh("tua", kini() - SEBULAN - 9)); s.taruh(&g, contoh("foto", kini())); }
                    // folder yang belum sempat terisi tidak menghapus warisan dari build sebelumnya
                    1 => { assert!(s.ambil(&umum).await.is_none() && s.ambil(&g).await.is_none()); s.taruh(&k("/b/"), contoh("lain", kini())); }
                    _ => {
                        for (j, isi) in [("/a/", Some("artikel")), ("/b/", Some("lain")), ("/tua/", None), ("/c/", None)] { assert_eq!(s.halaman_lama(&k(j)).await.map(|i| i.badan.clone()), isi.map(Bytes::from), "{j}"); }
                        assert!(s.wariskan(&g).await && !s.wariskan(&g).await && !s.wariskan(&k("/c/")).await);
                        assert_eq!((s.ambil(&g).await.unwrap().isi.badan.clone(), s.jumlah().0), (Bytes::from("foto"), 1));
                    }
                }
                sampai(|| s.panas.borrow().is_empty()).await;
            });
        }
        let _ = fs::remove_dir_all(&d);
    }
    #[test]
    fn gagal_menulis() {
        let d = folder("gagal");
        jalankan(async {
            let s = Simpanan::buka(&d, "b", 1 << 20).unwrap();
            sampai(|| s.lengkap.get()).await;
            let (a, b) = (k("/a/"), k("/b/"));
            s.taruh(&a, contoh("lama", kini() - 2000));
            sampai(|| s.panas.borrow().is_empty()).await;
            // berkas dan folder yang menghalangi membuat semua tulisan gagal
            let p = letak(s.folder(), a.sidik);
            fs::create_dir(p.with_extension("tmp")).unwrap();
            fs::write(s.folder().join(&format!("{:032x}", b.sidik)[..2]), "").unwrap();
            for (k, isi) in [(&a, "baru"), (&b, "baru juga")] { s.taruh(k, contoh(isi, kini())); }
            sampai(|| s.keluh.get() > 0 && s.penulis.available_permits() == 1).await;
            tokio::time::sleep(std::time::Duration::from_millis(40)).await;
            for (k, isi) in [(&a, "baru"), (&b, "baru juga")] { assert_eq!(s.ambil(k).await.unwrap().isi.badan, isi, "tetap di RAM"); }
            // kalau sudah keluar dari RAM, salinan lama yang dipakai harus dianggap setua aslinya
            s.tuliskan(nomor(a.sidik));
            s.keluar_panas(nomor(a.sidik));
            sampai(|| s.indeks.borrow()[&nomor(a.sidik)].waktu == 0).await;
            let x = s.ambil(&a).await.unwrap();
            assert_eq!((x.isi.badan.clone(), x.waktu), (Bytes::from("lama"), x.isi.waktu));
        });
        let _ = fs::remove_dir_all(&d);
    }
    #[test]
    fn umur_bertahan_setelah_dinyalakan_ulang() {
        let (d, t) = (folder("umur"), kini() - 1000);
        jalankan(async {
            let s = Simpanan::buka(&d, "b", 1 << 20).unwrap();
            sampai(|| s.lengkap.get()).await;
            s.taruh(&k("/a/"), contoh("a", t));
            sampai(|| s.panas.borrow().is_empty()).await;
            s.hangus_sampai.set(t);
            s.catat_tanda();
            sampai(|| fs::read_to_string(s.folder().join("tanda")).is_ok_and(|x| x.len() > 5)).await;
        });
        jalankan(async {
            let s = Simpanan::buka(&d, "b", 1 << 20).unwrap();
            sampai(|| s.lengkap.get()).await;
            let x = s.ambil(&k("/a/")).await.unwrap();
            assert!(x.waktu == t && x.hangus, "tulisan yang terlambat tidak membuat isi lama tampak baru");
        });
        let _ = fs::remove_dir_all(&d);
    }
    #[test]
    fn batas_ukuran() {
        let d = folder("batas");
        jalankan(async {
            let s = Simpanan::buka(&d, "b", 40_960).unwrap();
            sampai(|| s.lengkap.get()).await;
            for n in 0..30 { let mut i = contoh(&"x".repeat(1000), kini() - 1000 + n); i.etag = n as u64; s.taruh(&k(&format!("/{n}/")), i); }
            sampai(|| s.panas.borrow().is_empty()).await;
            assert!(s.jumlah().0 <= 10 && s.jumlah().1 == s.jumlah().0 as u64 * 4096, "dihitung per petak 4 KB: {:?}", s.jumlah());
            assert!(s.ambil(&k("/0/")).await.is_none() && s.ambil(&k("/29/")).await.is_some());
            sampai(|| pindai(s.folder()).len() == s.jumlah().0).await;
            assert_eq!(size_of::<(u64, Catatan)>(), 24, "ukuran catatan per berkas");
        });
        let _ = fs::remove_dir_all(&d);
    }
}
