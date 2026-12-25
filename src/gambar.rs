//! Mengecilkan gambar untuk /_next/image tanpa Node: byte masuk, byte keluar, tanpa jaringan dan tanpa disk.
//!
//! JPEG dan WebP sama-sama menyimpan terang dan warna terpisah (YCbCr 4:2:0), jadi gambarnya tidak pernah dijadikan RGB.
//! Baris JPEG dan PNG dikecilkan sambil dibaca, sehingga yang tinggal di RAM hanya belasan baris asal dan hasil jadinya.
//! Aturannya mengikuti server/image-optimizer milik Next 16.5. Yang tidak bisa ditiru persis dikembalikan sebagai `Hasil::Node`.
use libwebp_sys as webp;
use mozjpeg_sys as _;
use std::{ffi::{c_int, c_void}, mem::{swap, take, zeroed}, ptr::{null, null_mut}, time::{Duration, Instant}};

const JPEG: &str = "image/jpeg";
const PNG: &str = "image/png";
const WEBP: &str = "image/webp";
const GIF: &str = "image/gif";
const AVIF: &str = "image/avif";
const SVG: &str = "image/svg+xml";
const JP2: &str = "image/jp2";
const PDF: &str = "application/pdf";
/// limitInputPixels bawaan sharp. Di atas ini sharp menolak dan Next mengirim berkas asalnya.
const BATAS_TITIK: usize = 0x3fff * 0x3fff;
/// JPEG bertahap dan WebP tanpa susut harus ditampung utuh di RAM (3 dan 4 byte per titik), begitu pula gambar jadinya (1,5 byte),
/// jadi luasnya dibatasi lebih ketat.
const BATAS_TAMPUNG: usize = 16_000_000;
/// Alfa ditulis tanpa susut, dan penulisnya butuh 10 sampai 40 byte per titik. Hasil bening yang lebih luas dari ini diserahkan ke Node.
const BATAS_ALFA: usize = 4_000_000;
/// Lama terbanyak mengolah satu gambar, sama dengan batas yang diberikan Next ke sharp.
const BATAS_WAKTU: Duration = Duration::from_secs(7);
/// Profil warna lebih besar dari ini biasanya berisi tabel, bukan sekadar matriks.
const BATAS_ICC: usize = 64 << 10;

pub enum Hasil {
    /// Gambar jadi beserta jenisnya.
    Baru(Vec<u8>, &'static str),
    /// Kirim byte asalnya dengan jenis ini. `true` kalau karena gagal diolah: umurnya cukup minimumCacheTTL.
    Asal(&'static str, bool),
    /// Tolak dengan status dan pesan yang sama dengan Next.
    Tolak(u16, &'static str),
    /// Di luar kemampuan modul ini, biar Node yang mengerjakan. Isinya alasan untuk catatan.
    Node,
}

#[derive(Clone, Copy)]
pub struct Setelan {
    /// `method` libwebp, 0 paling ringan sampai 6 paling hemat byte. sharp memakai 4; dengan 2 ongkosnya sepertiga dan berkasnya 4% lebih besar.
    pub usaha: i32,
    /// Tabel kuantisasi JPEG milik mozjpeg: 0 bawaan JPEG, 2 disetel untuk MS-SSIM, 3 yang dipakai sharp.
    pub tabel: i32,
    /// Tabel Huffman JPEG dihitung sendiri per gambar: berkas 3% lebih kecil, tapi seluruh koefisiennya harus ditampung dulu di RAM.
    pub huffman: bool,
    /// JPEG boleh dikecilkan saat dibaca selama lanczos masih kebagian mengecilkan paling sedikit segini kali.
    pub sisa: f64,
    /// PNG padat dijadikan JPEG untuk peminta tanpa WebP. Next mengirim PNG berpalet, jadi bawaannya diserahkan ke Node.
    pub png_ke_jpeg: bool,
    /// WebP yang tidak perlu dikecilkan dikirim utuh kalau besarnya paling banyak segini byte per titik. Next selalu menulis ulang; 0 berarti ikut Next.
    pub utuh: f64,
    /// dangerouslyAllowSVG
    pub svg: bool,
}
impl Default for Setelan { fn default() -> Self { Setelan { usaha: 2, tabel: 2, huffman: false, sisa: 1.2, png_ke_jpeg: false, utuh: 0.0, svg: false } } }

enum Batal { Rusak, Utuh, Node }

/// Yang diminta untuk satu gambar.
struct Tugas<'a> { lebar: usize, webp: bool, s: &'a Setelan, batas: Instant }
impl Tugas<'_> {
    /// Ukuran hasil sebelum baris dan kolomnya ditukar. Sisi WebP paling panjang 16383 titik; di atas itu sharp gagal menulisnya.
    fn ukuran(&self, arah: Arah, lebar: usize, tinggi: usize) -> Result<(usize, usize), Batal> {
        let (l, t) = arah.ukuran(lebar, tinggi, self.lebar);
        if self.webp && l.max(t) > 0x3fff { return Err(Batal::Rusak); }
        if l * t > BATAS_TAMPUNG { return Err(Batal::Node); } // hasil yang besar
        Ok((l, t))
    }
}

/// Dipanggil dari C: bukan nol kalau waktunya sudah habis.
extern "C" fn habis(batas: *const c_void) -> c_int { (Instant::now() > unsafe { *batas.cast::<Instant>() }) as c_int }

/// Mengolah satu gambar. `webp` benar kalau peminta menyebut image/webp di Accept.
pub fn olah(isi: &[u8], lebar: usize, mutu: u8, webp: bool, s: &Setelan) -> Hasil {
    let Some(jenis) = kenali(isi) else { return Hasil::Node };
    match jenis {
        PDF => return Hasil::Tolak(400, "The requested resource isn't a valid image."),
        SVG if !s.svg => return Hasil::Tolak(400, "\"url\" parameter is valid but image type is not allowed"),
        PNG if png_berlebih(isi) => return Hasil::Tolak(400, "Invalid PNG: too many chunks"),
        JPEG | PNG | WEBP | GIF | AVIF | JP2 => {}
        _ => return Hasil::Asal(jenis, false),
    }
    if bergerak(isi, jenis) { return Hasil::Asal(jenis, false); }
    let t = Tugas { lebar, webp, s, batas: Instant::now() + BATAS_WAKTU };
    let gambar = match jenis {
        JPEG => baca_jpeg(isi, &t),
        WEBP => baca_webp(isi, &t),
        PNG => baca_png(isi, &t),
        // sharp yang dikunci Next tidak punya pembaca JPEG 2000, jadi Next pun mengirim berkas asalnya
        JP2 => Err(Batal::Rusak),
        GIF => Err(Batal::Node),
        _ => Err(Batal::Node),
    };
    match gambar.map(|g| if webp { (tulis_webp(g, mutu, &t), WEBP) } else { (tulis_jpeg(g, mutu, s), JPEG) }) {
        Ok((Some(b), jadi)) => Hasil::Baru(b, jadi),
        Ok((None, _)) | Err(Batal::Rusak) => Hasil::Asal(jenis, true),
        Err(Batal::Utuh) => Hasil::Asal(jenis, false),
        Err(Batal::Node) => Hasil::Node,
    }
}

// ---------- mengenali ----------

fn be32(b: &[u8], i: usize) -> Option<usize> { Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize) }

/// Sama dengan detect-content-type.js, kecuali tebakan terakhirnya (SVG berawalan spasi dan sejenisnya) yang diserahkan ke Node.
pub fn kenali(b: &[u8]) -> Option<&'static str> {
    let kotak = |merek: &[u8]| b.len() >= 12 && be32(b, 0).is_some_and(|n| n >= 16 && n <= b.len()) && &b[4..8] == b"ftyp" && &b[8..12] == merek;
    const AWAL: [(&[u8], &str); 5] = [(b"\xff\xd8\xff", JPEG), (b"\x89PNG\r\n\x1a\n", PNG), (b"GIF8", GIF), (b"<?xml", SVG), (b"<svg", SVG)];
    const LAIN: [(&[u8], &str); 11] = [
        (b"\0\0\x01\0", "image/x-icon"), (b"icns", "image/x-icns"), (b"II*\0", "image/tiff"), (b"MM\0*", "image/tiff"), (b"II+\0", "image/tiff"), (b"MM\0+", "image/tiff"),
        (b"BM", "image/bmp"), (b"\xff\x0a", "image/jxl"), (b"\0\0\0\x0cJXL \r\n\x87\n", "image/jxl"), (b"%PDF-", PDF), (b"\0\0\0\x0cjP  \r\n\x87\n", JP2)];
    if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") { return Some(WEBP); }
    let cari = |d: &[(&[u8], &'static str)]| d.iter().find(|(x, _)| b.starts_with(x)).map(|x| x.1);
    cari(&AWAL).or_else(|| kotak(b"avif").then_some(AVIF)).or_else(|| cari(&LAIN[..9])).or_else(|| kotak(b"heic").then_some("image/heic")).or_else(|| cari(&LAIN[9..]))
}

/// Gambar bergerak dikirim utuh. Urutan pemeriksaannya sama dengan pustaka is-animated yang dibawa Next.
fn bergerak(b: &[u8], jenis: &str) -> bool {
    match jenis {
        WEBP => b.len() >= 30 && &b[12..16] == b"VP8X" && b[20] & 2 != 0,
        PNG => {
            let (mut i, mut animasi, mut data, mut lalu) = (8, false, false, [0u8; 4]);
            while let (Some(n), Some(t)) = (be32(b, i), b.get(i + 4..i + 8)) {
                match t {
                    b"acTL" => animasi = true,
                    b"IDAT" if !animasi || !matches!(&lalu, b"fcTL" | b"IDAT") => return false,
                    b"IDAT" => data = true,
                    b"fdAT" => return data && matches!(&lalu, b"fcTL" | b"fdAT"),
                    _ => {}
                }
                lalu.copy_from_slice(t);
                i += n + 12;
            }
            false
        }
        GIF => {
            let ambil = |i: usize| b.get(i).copied().unwrap_or(0) as usize;
            let tabel = |i: usize| if ambil(i) & 128 != 0 { 3 << ((ambil(i) & 7) + 1) } else { 0 };
            let blok = |mut i: usize| { while ambil(i) != 0 { i += ambil(i) + 1; } i + 1 };
            let (mut i, mut n) = (13 + tabel(10), 0);
            while n < 2 && i < b.len() {
                match b[i] { 0x2c => { n += 1; i = blok(i + 11 + tabel(i + 9)); } 0x21 => i = blok(i + 2), _ => break }
            }
            n > 1
        }
        _ => false,
    }
}

/// validate-png-chunks.js: lebih dari 1000 potongan sebelum data (atau 100000 saat menelusuri APNG) ditolak.
fn png_berlebih(b: &[u8]) -> bool {
    let (mut i, mut animasi, mut data, mut bingkai, mut lalu, mut n) = (8, false, false, false, [0u8; 4], 0);
    while let (Some(p), Some(t)) = (be32(b, i), b.get(i + 4..i + 8)) {
        let berhenti = t == b"IDAT" && (!animasi || !matches!(&lalu, b"fcTL" | b"IDAT"));
        if !data {
            if i + p + 12 > b.len() { return false; }
            if t == b"IDAT" { if berhenti || bingkai { return false; } data = true; }
        }
        if n == if data { 100_000 } else { 1000 } { return true; }
        if data && (berhenti || t == b"fdAT") { return false; }
        bingkai |= t == b"fdAT";
        animasi |= t == b"acTL";
        lalu.copy_from_slice(t);
        i += p + 12;
        n += 1;
    }
    false
}

/// Nilai Orientation (1 sampai 8) dari blok TIFF, dengan batas yang sama seperti sanitize-exif.js.
fn arah_exif(t: &[u8]) -> Option<u8> {
    let kecil = match t.get(..2)? { b"II" => true, b"MM" => false, _ => return None };
    let baca = |i: usize, n: usize| Some(t.get(i..i.checked_add(n)?)?.iter().enumerate().fold(0u32, |a, (k, &x)| a | (x as u32) << (8 * if kecil { k } else { n - 1 - k })));
    if baca(2, 2)? != 42 { return None; }
    let ifd = baca(4, 4)? as usize;
    let n = (baca(ifd, 2)? as usize).min((t.len() - ifd - 2) / 12).min(8192);
    let e = (0..n).map(|i| ifd + 2 + i * 12).find(|&e| baca(e, 2) == Some(0x112))?;
    let ukuran = match baca(e + 2, 2)? { 1 | 6 => 1, 3 | 8 => 2, 4 | 9 => 4, _ => return None };
    let total = baca(e + 4, 4)? as usize * ukuran;
    let dari = if total <= 4 { e + 8 } else { baca(e + 8, 4)? as usize };
    if total == 0 || dari + total > t.len() { return None; }
    baca(dari, ukuran).filter(|v| (1..=8).contains(v)).map(|v| v as u8)
}
/// Blok EXIF kadang diawali "Exif\0\0", kadang langsung TIFF.
fn arah_blok(t: &[u8]) -> Option<u8> { arah_exif(t.strip_prefix(b"Exif\0\0").unwrap_or(t)) }

/// Arah EXIF dan profil ICC dari penanda JPEG sebelum data gambarnya. Yang terakhir `true` kalau cara menyimpannya jarang
/// dipakai (aritmetika, tanpa susut, atau lebih dari 8 bit).
fn penanda_jpeg(b: &[u8]) -> (u8, Vec<u8>, bool) {
    let (mut i, mut arah, mut icc, mut langka) = (2, None, Vec::new(), false);
    loop {
        i += b[i..].iter().position(|&x| x == 255).unwrap_or(b.len() - i);
        i += b[i..].iter().position(|&x| x != 255).unwrap_or(b.len() - i);
        let Some(&m) = b.get(i) else { break };
        i += 1;
        match m { 0 | 1 | 0xd0..=0xd8 => continue, 0xd9 | 0xda => break, _ => {} }
        let Some(p) = b.get(i..i + 2) else { break };
        let akhir = (i + (u16::from_be_bytes([p[0], p[1]]) as usize).max(2)).min(b.len());
        let isi = &b[i + 2..akhir];
        if matches!(m, 0xc0..=0xcf) && !matches!(m, 0xc4 | 0xc8 | 0xcc) { langka |= m > 0xc2 || isi.first().is_some_and(|&x| x != 8); }
        if m == 0xe1 && arah.is_none() && isi.starts_with(b"Exif\0\0") { arah = Some(arah_blok(isi).unwrap_or(1)); }
        if m == 0xe2 && let Some([urut, _, p @ ..]) = isi.strip_prefix(b"ICC_PROFILE\0") { icc.push((*urut, p)); }
        i = akhir;
    }
    icc.sort_by_key(|x| x.0);
    (arah.unwrap_or(1), icc.into_iter().flat_map(|x| x.1).copied().collect(), langka)
}

/// Profil yang isinya sRGB dibuang, karena tanpa profil pun browser menganggapnya sRGB. Yang lain ikut dikirim bersama gambarnya,
/// jadi browser yang mengubah warnanya. sharp mengubahnya ke sRGB; tampilannya sama, tanpa ongkos hitung di sini.
fn periksa_icc(p: Vec<u8>, abu: bool) -> Result<Vec<u8>, Batal> {
    let angka = |i: usize| be32(&p, i).map(|x| x as i32 as f64 / 65536.0);
    let label = |n: &[u8]| (0..be32(&p, 128).unwrap_or(0).min(100)).map(|i| 132 + i * 12).find(|&i| p.get(i..i + 4) == Some(n)).and_then(|i| be32(&p, i + 4));
    let kurva = |i: usize, x: f64| -> Option<f64> {
        let bagi = |k: usize| Some(u16::from_be_bytes(p.get(i + 12 + k * 2..i + 14 + k * 2)?.try_into().ok()?) as f64);
        if p.get(i..i + 4)? == b"curv" {
            return Some(match be32(&p, i + 8)? { 0 => x, 1 => x.powf(bagi(0)? / 256.0), n => bagi((x * (n - 1) as f64).round() as usize)? / 65535.0 });
        }
        let (jenis, k) = (*p.get(i + 9)?, |n: usize| angka(i + 12 + n * 4));
        match jenis { 0 => Some(x.powf(k(0)?)), 3 | 4 if x >= k(4)? => Some((k(1)? * x + k(2)?).powf(k(0)?)), 3 | 4 => Some(k(3)? * x), _ => None }
    };
    const TITIK: [(f64, f64); 4] = [(0.1, 0.01002), (0.25, 0.05088), (0.5, 0.21404), (0.75, 0.52252)];
    let srgb = || {
        let dekat = |n: &[u8], w: [f64; 3]| label(n).is_some_and(|i| (0..3).all(|k| angka(i + 8 + k * 4).is_some_and(|x| (x - w[k]).abs() < 0.004)));
        dekat(b"rXYZ", [0.4361, 0.2225, 0.0139]) && dekat(b"gXYZ", [0.3851, 0.7169, 0.0971]) && dekat(b"bXYZ", [0.1431, 0.0606, 0.7139])
    };
    let lengkung = |n: &[u8]| label(n).is_some_and(|i| TITIK.iter().all(|&(x, y)| kurva(i, x).is_some_and(|z| (z - y).abs() < 0.012)));
    match p.get(16..20) {
        Some(b"RGB ") if !abu && label(b"A2B0").is_none() && srgb() && lengkung(b"rTRC") && lengkung(b"gTRC") && lengkung(b"bTRC") => Ok(Vec::new()),
        Some(b"RGB ") if !abu && p.len() <= BATAS_ICC => Ok(p),
        Some(b"GRAY") if abu && lengkung(b"kTRC") => Ok(Vec::new()),
        None => Ok(Vec::new()),
        // profil RGB pada gambar abu-abu diabaikan libvips
        Some(b"RGB ") if abu => Ok(Vec::new()),
        _ => Err(Batal::Node),
    }
}

// ---------- bidang dan pengecil ----------

/// Satu bidang sampel 8 bit. Lebar dan tingginya diganjal ke kelipatan 16, supaya pembaca dan penulis JPEG bisa langsung memakainya.
struct Bidang { isi: Vec<u8>, langkah: usize, lebar: usize, tinggi: usize }
impl Bidang {
    fn baru(lebar: usize, tinggi: usize, nilai: u8) -> Bidang {
        let langkah = lebar.next_multiple_of(16);
        Bidang { isi: vec![nilai; langkah * tinggi.next_multiple_of(16)], langkah, lebar, tinggi }
    }
    fn baris(&mut self, i: usize) -> &mut [u8] { &mut self.isi[i * self.langkah..][..self.langkah] }
    /// Mengisi ganjalan dengan salinan tepinya.
    fn ganjal(&mut self) {
        for i in 0..self.tinggi { let n = self.lebar; let b = self.baris(i); let x = b[n - 1]; b[n..].fill(x); }
        let (l, t) = (self.langkah, self.tinggi);
        for i in t..self.isi.len() / l { self.isi.copy_within((t - 1) * l..t * l, i * l); }
    }
    /// Menukar baris dan kolom, per kotak 16x16 supaya hemat cache.
    fn tukar(&self) -> Bidang {
        let mut h = Bidang::baru(self.tinggi, self.lebar, 0);
        for a in (0..self.tinggi).step_by(16) {
            for b in (0..self.lebar).step_by(16) {
                for y in a..(a + 16).min(self.tinggi) { for x in b..(b + 16).min(self.lebar) { h.isi[x * h.langkah + y] = self.isi[y * self.langkah + x]; } }
            }
        }
        h
    }
}

/// Pengubah rentang nilai: keluar = masuk * kali + tambah. JPEG memakai 0..255, WebP memakai 16..235 untuk terang dan 16..240 untuk warna.
#[derive(Clone, Copy, PartialEq)]
struct Rentang { kali: f64, tambah: f64 }
const TETAP: Rentang = Rentang { kali: 1.0, tambah: 0.0 };
/// Isi pertama untuk terang, kedua untuk warna.
const KE_WEBP: [Rentang; 2] = [Rentang { kali: 219.0 / 255.0, tambah: 16.0 }, Rentang { kali: 224.0 / 255.0, tambah: 128.0 - 128.0 * 224.0 / 255.0 }];
const KE_JPEG: [Rentang; 2] = [Rentang { kali: 255.0 / 219.0, tambah: -16.0 * 255.0 / 219.0 }, Rentang { kali: 255.0 / 224.0, tambah: 128.0 - 128.0 * 255.0 / 224.0 }];

/// Satu sumbu dari satu bidang: letak setiap sampel hasil di antara sampel asalnya.
struct Sumbu { masuk: usize, pusat: Vec<f64>, langkah: f64, lurus: bool }
impl Sumbu {
    /// `rapat` adalah jumlah sampel asal per titik gambar (pembilang, penyebut), `kali` 2 untuk bidang warna yang hasilnya separuh.
    fn baru(asal: usize, hasil: usize, rapat: (usize, usize), kali: usize, balik: bool) -> Sumbu {
        let (masuk, keluar) = ((asal * rapat.0).div_ceil(rapat.1), hasil.div_ceil(kali));
        let (kecil, rapat_) = (asal as f64 / hasil as f64, rapat.0 as f64 / rapat.1 as f64);
        let pusat = (0..keluar).map(|j| {
            // sampel warna terakhir dari ukuran ganjil hanya menutup satu titik, bukan dua
            let tengah = (j * kali + ((j + 1) * kali).min(hasil)) as f64 / 2.0 * kecil;
            (if balik { asal as f64 - tengah } else { tengah }) * rapat_ - 0.5
        }).collect();
        Sumbu { masuk, pusat, langkah: kali as f64 * kecil * rapat_, lurus: !balik && kali * asal * rapat.0 == hasil * rapat.1 && masuk == keluar }
    }
}

/// Bobot lanczos3 untuk satu sumbu, bilangan bulat 14 bit. Sampel di luar tepi dilipat ke tepinya.
struct Tapis { awal: Vec<u32>, bobot: Vec<i16>, n: usize }
impl Tapis {
    fn baru(s: &Sumbu, kali: f64, kelipatan: usize) -> Tapis {
        const RAPAT: f32 = 128.0;
        let tabel: Vec<f32> = (0..=3 * RAPAT as usize + 1).map(|i| if i == 0 { 1.0 } else { let x = std::f32::consts::PI * i as f32 / RAPAT; if i as f32 >= 3.0 * RAPAT { 0.0 } else { 3.0 * x.sin() * (x / 3.0).sin() / (x * x) } }).collect();
        let (skala, banyak) = (s.langkah.max(1.0), s.pusat.len());
        let (jangkau, ujung) = (3.0 * skala, s.masuk as isize - 1);
        let muat = (2.0 * jangkau) as usize + 2;
        let (mut awal, mut penuh, mut kasar, mut n) = (Vec::with_capacity(banyak), vec![0i16; muat * banyak], vec![0f32; muat], 1);
        for (keluar, &pusat) in penuh.chunks_exact_mut(muat).zip(&s.pusat) {
            let (kiri, kanan) = ((pusat - jangkau).ceil() as isize, (pusat + jangkau).floor() as isize);
            let dasar = kiri.clamp(0, ujung);
            kasar.fill(0.0);
            for k in kiri..=kanan {
                let x = ((k as f64 - pusat) / skala).abs() as f32 * RAPAT;
                let (i, sisa) = (x as usize, x.fract());
                if i + 1 < tabel.len() { kasar[(k.clamp(0, ujung) - dasar) as usize] += tabel[i] + (tabel[i + 1] - tabel[i]) * sisa; }
            }
            // sisa pembulatan dioper ke bobot berikutnya, jadi jumlahnya selalu tepat
            let (besar, mut sisa) = ((16384.0 * kali) as f32 / kasar.iter().sum::<f32>(), 0.0);
            for (b, k) in keluar.iter_mut().zip(&kasar) { let x = k * besar + sisa; let bulat = x.round(); sisa = x - bulat; *b = bulat as i16; }
            let mula = keluar.iter().position(|&x| x != 0).unwrap_or(0);
            let akhir = keluar.iter().rposition(|&x| x != 0).unwrap_or(0) + 1;
            keluar.copy_within(mula..akhir, 0);
            keluar[akhir - mula..].fill(0);
            awal.push(dasar as u32 + mula as u32);
            n = n.max(akhir - mula);
        }
        let lebar = n.next_multiple_of(kelipatan);
        let mut bobot = vec![0i16; lebar * banyak];
        for (a, b) in bobot.chunks_exact_mut(lebar).zip(penuh.chunks_exact(muat)) { let k = lebar.min(muat); a[..k].copy_from_slice(&b[..k]); }
        Tapis { awal, bobot, n: lebar }
    }
}

/// Mengecilkan satu bidang sambil barisnya berdatangan. Tegak dulu (barisnya jadi sedikit), baru mendatar.
struct Pengecil { datar: Tapis, tegak: Tapis, cincin: Vec<u8>, muat: usize, langkah: usize, lebar: usize, tinggi: usize, masuk: usize, baris: usize, balik: bool, tengah: Vec<i16>, bulat: i32, hasil: Bidang }

/// Tujuan baris-baris satu komponen: langsung ke hasil kalau ukurannya sama, lewat pengecil kalau tidak.
enum Tampung { Lurus { hasil: Bidang, masuk: usize, rentang: Rentang }, Kecil(Box<Pengecil>) }
impl Tampung {
    /// `borong`: jumlah baris terbanyak yang datang sekaligus.
    fn baru(x: Sumbu, mut y: Sumbu, borong: usize, rentang: Rentang) -> Tampung {
        let hasil = Bidang::baru(x.pusat.len(), y.pusat.len(), 0);
        if x.lurus && y.lurus { return Tampung::Lurus { hasil, masuk: 0, rentang }; }
        // baris masuk datang dari atas, jadi kalau dibalik yang dibalik letak tulisnya
        let balik = y.pusat[0] > y.pusat[y.pusat.len() - 1];
        if balik { y.pusat.reverse(); }
        let (datar, tegak) = (Tapis::baru(&x, rentang.kali, 4), Tapis::baru(&y, 1.0, 1));
        let (langkah, muat) = (x.masuk.next_multiple_of(16), tegak.n + borong);
        Tampung::Kecil(Box::new(Pengecil { cincin: vec![0; langkah * muat], tengah: vec![0; langkah + datar.n], muat, langkah, lebar: x.masuk, tinggi: y.masuk, masuk: 0, baris: 0, balik, bulat: (rentang.tambah * 1048576.0) as i32 + (1 << 19), datar, tegak, hasil }))
    }
    /// Tempat menulis baris ke-`i` dari kiriman berikutnya.
    fn tempat(&mut self, i: usize) -> *mut u8 {
        match self {
            Tampung::Lurus { hasil, masuk, .. } => hasil.baris(*masuk + i).as_mut_ptr(),
            Tampung::Kecil(p) => { let b = (p.masuk + i) % p.muat; p.cincin[b * p.langkah..][..p.langkah].as_mut_ptr() }
        }
    }
    /// `n` baris baru sudah terisi.
    fn maju(&mut self, n: usize) {
        match self {
            Tampung::Lurus { hasil, masuk, rentang } => {
                if *rentang != TETAP { for i in *masuk..(*masuk + n).min(hasil.tinggi) { hitung::rentang(hasil.baris(i), *rentang); } }
                *masuk += n;
            }
            Tampung::Kecil(p) => p.maju(n),
        }
    }
    fn selesai(self) -> Bidang { match self { Tampung::Lurus { hasil, .. } => hasil, Tampung::Kecil(p) => p.hasil } }
}
impl Pengecil {
    fn maju(&mut self, n: usize) {
        self.masuk += n;
        let (cincin, muat, langkah) = (self.cincin.as_ptr(), self.muat, self.langkah);
        let mut alamat = [null::<u8>(); 64];
        let mut banyak = Vec::new();
        while self.baris < self.hasil.tinggi {
            let dari = self.tegak.awal[self.baris] as usize;
            let bobot = &self.tegak.bobot[self.baris * self.tegak.n..][..self.tegak.n.min(self.tinggi - dari)];
            if dari + bobot.len() > self.masuk && self.masuk < self.tinggi { break; }
            if bobot.len() > alamat.len() { banyak.resize(bobot.len(), null()); }
            let baris = if bobot.len() > alamat.len() { &mut banyak[..] } else { &mut alamat[..bobot.len()] };
            // SAFETY: letaknya selalu di dalam cincin, yang barisnya diganjal sampai kelipatan 16 sama seperti `tengah`.
            // `tengah` masih dilebihkan sepanjang satu tapis untuk bobot nol di ujung kanan.
            unsafe {
                for (k, b) in baris.iter_mut().enumerate() { *b = cincin.add((dari + k) % muat * langkah); }
                hitung::tegak(baris, bobot, self.lebar, self.tengah.as_mut_ptr());
                let (ke, lebar) = (if self.balik { self.hasil.tinggi - 1 - self.baris } else { self.baris }, self.hasil.lebar);
                hitung::datar(self.tengah.as_ptr(), &self.datar.awal, &self.datar.bobot, self.datar.n, self.bulat, &mut self.hasil.baris(ke)[..lebar]);
            }
            self.baris += 1;
        }
    }
}

/// Hitungan terdalam. Versi polos dan versi NEON menghasilkan angka yang sama persis.
mod hitung {
    #[cfg(target_arch = "aarch64")]
    pub use super::neon::*;
    #[cfg(not(target_arch = "aarch64"))]
    pub use super::polos::*;
}

mod polos {
    use super::Rentang;
    pub(super) fn rentang(b: &mut [u8], r: Rentang) {
        let (kali, tambah) = ((r.kali * 16384.0).round() as i32, (r.tambah * 64.0).round() as i32);
        for x in b { *x = (((((*x as i32) << 7) * kali + 16384 >> 15) + tambah + 32) >> 6).clamp(0, 255) as u8; }
    }
    /// Menjumlah beberapa baris berbobot. Hasilnya 6 bit di belakang koma.
    /// # Safety
    /// Setiap baris dan `keluar` harus muat `lebar` dibulatkan ke kelipatan 16.
    #[cfg(any(test, not(target_arch = "aarch64")))]
    pub unsafe fn tegak(baris: &[*const u8], bobot: &[i16], lebar: usize, keluar: *mut i16) {
        let mut jumlah = [0i32; 16];
        for x in (0..lebar).step_by(16) {
            jumlah.fill(128);
            for (b, &k) in baris.iter().zip(bobot) { let b = unsafe { &*b.add(x).cast::<[u8; 16]>() }; for i in 0..16 { jumlah[i] += b[i] as i32 * k as i32; } }
            for i in 0..16 { unsafe { *keluar.add(x + i) = (jumlah[i] >> 8) as i16; } }
        }
    }
    /// Menjumlah sampel bertetangga di satu baris, lalu membulatkannya ke 8 bit.
    /// # Safety
    /// `masuk` harus muat sampai bobot terakhir tiap sampel.
    pub unsafe fn datar(masuk: *const i16, awal: &[u32], bobot: &[i16], n: usize, bulat: i32, keluar: &mut [u8]) {
        for ((k, &a), b) in keluar.iter_mut().zip(awal).zip(bobot.chunks_exact(n)) {
            let mut x = bulat;
            for (i, &b) in b.iter().enumerate() { x += unsafe { *masuk.add(a as usize + i) } as i32 * b as i32; }
            *k = (x >> 20).clamp(0, 255) as u8;
        }
    }
}

#[cfg(target_arch = "aarch64")]
mod neon {
    use super::Rentang;
    use std::arch::aarch64::*;
    pub(super) fn rentang(b: &mut [u8], r: Rentang) {
        // SAFETY: potongannya tepat 16 byte, dan sisanya dikerjakan versi polos
        unsafe {
            let (kali, tambah) = (vdupq_n_s16((r.kali * 16384.0).round() as i16), vdupq_n_s16((r.tambah * 64.0).round() as i16));
            let hitung = |x: uint8x8_t| vqrshrun_n_s16::<6>(vaddq_s16(vqrdmulhq_s16(vreinterpretq_s16_u16(vshll_n_u8::<7>(x)), kali), tambah));
            let mut p = b.chunks_exact_mut(16);
            for k in &mut p { let x = vld1q_u8(k.as_ptr()); vst1q_u8(k.as_mut_ptr(), vcombine_u8(hitung(vget_low_u8(x)), hitung(vget_high_u8(x)))); }
            super::polos::rentang(p.into_remainder(), r);
        }
    }
    /// # Safety
    /// Setiap baris dan `keluar` harus muat `lebar` dibulatkan ke kelipatan 16.
    pub unsafe fn tegak(baris: &[*const u8], bobot: &[i16], lebar: usize, keluar: *mut i16) {
        unsafe {
            for x in (0..lebar).step_by(16) {
                let mut j = [vdupq_n_s32(0); 4];
                for (b, &k) in baris.iter().zip(bobot) {
                    let v = vld1q_u8(b.add(x));
                    let (a, b) = (vreinterpretq_s16_u16(vmovl_u8(vget_low_u8(v))), vreinterpretq_s16_u16(vmovl_high_u8(v)));
                    j[0] = vmlal_n_s16(j[0], vget_low_s16(a), k);
                    j[1] = vmlal_high_n_s16(j[1], a, k);
                    j[2] = vmlal_n_s16(j[2], vget_low_s16(b), k);
                    j[3] = vmlal_high_n_s16(j[3], b, k);
                }
                vst1q_s16(keluar.add(x), vrshrn_high_n_s32::<8>(vrshrn_n_s32::<8>(j[0]), j[1]));
                vst1q_s16(keluar.add(x + 8), vrshrn_high_n_s32::<8>(vrshrn_n_s32::<8>(j[2]), j[3]));
            }
        }
    }
    /// # Safety
    /// `masuk` harus muat sampai bobot terakhir tiap sampel, dan `n` kelipatan 4.
    pub unsafe fn datar(masuk: *const i16, awal: &[u32], bobot: &[i16], n: usize, bulat: i32, keluar: &mut [u8]) {
        unsafe { match n { 4 => tetap::<4>(masuk, awal, bobot, n, bulat, keluar), 8 => tetap::<8>(masuk, awal, bobot, n, bulat, keluar), 12 => tetap::<12>(masuk, awal, bobot, n, bulat, keluar), _ => tetap::<0>(masuk, awal, bobot, n, bulat, keluar) } }
    }
    #[inline(always)]
    unsafe fn tetap<const N: usize>(masuk: *const i16, awal: &[u32], bobot: &[i16], n: usize, bulat: i32, keluar: &mut [u8]) {
        let n = if N > 0 { N } else { n };
        let genap = keluar.len() / 4 * 4;
        assert!(awal.len() >= keluar.len() && bobot.len() >= keluar.len() * n);
        unsafe {
            let tambah = vdupq_n_s32(bulat);
            for x in (0..genap).step_by(4) {
                let mut j = [vdupq_n_s32(0); 4];
                let (b, a) = (bobot.as_ptr().add(x * n), awal.as_ptr().add(x));
                let p = [masuk.add(*a as usize), masuk.add(*a.add(1) as usize), masuk.add(*a.add(2) as usize), masuk.add(*a.add(3) as usize)];
                for k in (0..n).step_by(4) { for i in 0..4 { j[i] = vmlal_s16(j[i], vld1_s16(p[i].add(k)), vld1_s16(b.add(i * n + k))); } }
                let s = vshrq_n_s32::<20>(vaddq_s32(vpaddq_s32(vpaddq_s32(j[0], j[1]), vpaddq_s32(j[2], j[3])), tambah));
                let s = vqmovn_s32(s);
                vst1_lane_u32::<0>(keluar.as_mut_ptr().add(x).cast(), vreinterpret_u32_u8(vqmovun_s16(vcombine_s16(s, s))));
            }
            super::polos::datar(masuk, &awal[genap..], &bobot[genap * n..], n, bulat, &mut keluar[genap..]);
        }
    }
}

// ---------- membaca ----------

/// Gambar yang siap ditulis: ukurannya sudah jadi, rentang nilainya sudah sesuai tujuan. Tanpa `warna` berarti abu-abu.
struct Gambar { terang: Bidang, warna: Option<[Bidang; 2]>, tembus: Option<Bidang>, icc: Vec<u8> }

/// Ukuran hasil. Gambar tidak pernah diperbesar, dan tingginya dibulatkan seperti sharp.
fn ukuran(lebar: usize, tinggi: usize, minta: usize) -> (usize, usize) {
    if minta >= lebar { (lebar, tinggi) } else { (minta, ((tinggi as f64 / (lebar as f64 / minta as f64)).round_ties_even() as usize).max(1)) }
}

/// Arah EXIF dipecah jadi: cermin mendatar, cermin tegak, lalu tukar baris dan kolom.
#[derive(Clone, Copy)]
struct Arah { datar: bool, tegak: bool, tukar: bool }
impl Arah {
    fn baru(n: u8) -> Arah { Arah { datar: matches!(n, 2 | 3 | 7 | 8), tegak: matches!(n, 3 | 4 | 6 | 7), tukar: n >= 5 } }
    /// Ukuran hasil sebelum baris dan kolomnya ditukar.
    fn ukuran(self, lebar: usize, tinggi: usize, minta: usize) -> (usize, usize) {
        if self.tukar { let (a, b) = ukuran(tinggi, lebar, minta); (b, a) } else { ukuran(lebar, tinggi, minta) }
    }
    fn ada(self) -> bool { self.datar || self.tegak || self.tukar }
    fn pasang(self, b: Bidang) -> Bidang { if self.tukar { b.tukar() } else { b } }
}

#[repr(C)]
#[derive(Default)]
struct KepalaC { lebar: c_int, tinggi: c_int, komponen: c_int, ruang: c_int, bertahap: c_int, h: [c_int; 4], v: [c_int; 4] }
#[repr(C)]
struct BidangC { isi: *const u8, langkah: c_int }
unsafe extern "C" {
    fn azn_jpeg_buka(isi: *const u8, panjang: usize, k: *mut KepalaC) -> *mut c_void;
    fn azn_jpeg_mulai(b: *mut c_void, dct: *const c_int, habis: extern "C" fn(*const c_void) -> c_int, batas: *const c_void) -> c_int;
    fn azn_jpeg_baris(b: *mut c_void, baris: *const *const *mut u8) -> c_int;
    fn azn_jpeg_tutup(b: *mut c_void);
    fn azn_jpeg_tulis(b: *const BidangC, komponen: c_int, lebar: c_int, tinggi: c_int, mutu: c_int, tabel: c_int, huffman: c_int, icc: *const u8, icc_panjang: usize, tampung: extern "C" fn(*const u8, usize, *mut c_void) -> c_int, ke: *mut c_void) -> c_int;
}
struct PembacaJpeg(*mut c_void);
impl Drop for PembacaJpeg { fn drop(&mut self) { unsafe { azn_jpeg_tutup(self.0) } } }

fn baca_jpeg(isi: &[u8], tugas: &Tugas) -> Result<Gambar, Batal> {
    let (arah, icc, langka) = penanda_jpeg(isi);
    if langka { return Err(Batal::Node); } // cara simpan JPEG
    let mut k = KepalaC::default();
    let p = PembacaJpeg(unsafe { azn_jpeg_buka(isi.as_ptr(), isi.len(), &mut k) });
    if p.0.is_null() { return Err(Batal::Rusak); }
    let (lebar, tinggi, n) = (k.lebar as usize, k.tinggi as usize, k.komponen as usize);
    let (h, v) = (k.h.map(|x| x as usize), k.v.map(|x| x as usize));
    // ruang warna libjpeg: 1 abu-abu, 3 YCbCr. Lainnya RGB, CMYK, atau YCCK
    if !matches!((k.ruang, n), (1, 1) | (3, 3)) { return Err(Batal::Node); } // JPEG bukan YCbCr
    if v[0] > 2 || n == 3 && (h[1] != h[2] || v[1] != v[2] || h[0] % h[1] != 0 || v[0] % v[1] != 0) { return Err(Batal::Node); } // susunan warna JPEG
    if lebar * tinggi > BATAS_TITIK { return Err(Batal::Rusak); }
    if k.bertahap != 0 && lebar * tinggi > BATAS_TAMPUNG { return Err(Batal::Node); } // JPEG bertahap yang besar
    let (arah, icc) = (Arah::baru(arah), periksa_icc(icc, n == 1)?);
    let (l, t) = tugas.ukuran(arah, lebar, tinggi)?;
    // Blok 8x8 bisa langsung dibongkar jadi 4x4, 2x2, atau 1x1. Dipilih yang terkecil selama masih ada yang dikecilkan lanczos.
    let cukup = |d: usize, kali: usize, i: usize| (kali * lebar * h[i] * d) as f64 >= tugas.s.sisa * (l * h[0] * 8) as f64 && (kali * tinggi * v[i] * d) as f64 >= tugas.s.sisa * 0.99 * (t * v[0] * 8) as f64;
    let pilih = |kali: usize, i: usize| [1, 2, 4].into_iter().find(|&d| cukup(d, kali, i)).unwrap_or(8);
    let terang = pilih(1, 0);
    let warna = if n == 3 { if terang == 1 { 1 } else { pilih(2, 1).min(terang * 2) } } else { 8 };
    let dct = [terang, warna, warna];
    let rentang = if tugas.webp { KE_WEBP } else { [TETAP; 2] };
    let mut bidang: Vec<Tampung> = (0..n).map(|i| {
        let kali = if i == 0 { 1 } else { 2 };
        Tampung::baru(Sumbu::baru(lebar, l, (h[i] * dct[i], h[0] * 8), kali, arah.datar), Sumbu::baru(tinggi, t, (v[i] * dct[i], v[0] * 8), kali, arah.tegak), v[i] * dct[i], rentang[i.min(1)])
    }).collect();
    // JPEG bertahap dibongkar seluruhnya di sini, yang biasa baru dibaca per baris di bawah
    if unsafe { azn_jpeg_mulai(p.0, dct.map(|d| d as c_int).as_ptr(), habis, (&raw const tugas.batas).cast()) } == 0 { return Err(Batal::Rusak); }
    let mut baris = [[null_mut::<u8>(); 32]; 3];
    for _ in 0..tinggi.div_ceil(8 * v[0]) {
        for i in 0..n { for r in 0..v[i] * dct[i] { baris[i][r] = bidang[i].tempat(r); } }
        if unsafe { azn_jpeg_baris(p.0, [baris[0].as_ptr(), baris[1].as_ptr(), baris[2].as_ptr()].as_ptr()) } == 0 { return Err(Batal::Rusak); }
        for i in 0..n { bidang[i].maju(v[i] * dct[i]); }
    }
    drop(p);
    let mut b = bidang.into_iter().map(|b| arah.pasang(b.selesai()));
    let terang = b.next().ok_or(Batal::Rusak)?;
    Ok(Gambar { terang, warna: b.next().zip(b.next()).map(|(a, b)| [a, b]), tembus: None, icc })
}

/// Potongan-potongan di dalam bungkus RIFF: nama dan isinya.
fn potongan_riff(b: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut i = 12;
    std::iter::from_fn(move || {
        let n = u32::from_le_bytes(b.get(i + 4..i + 8)?.try_into().ok()?) as usize;
        let x = (b.get(i..i + 4)?, b.get(i + 8..i + 8 + n)?);
        i += 8 + n + (n & 1);
        Some(x)
    })
}

fn baca_webp(isi: &[u8], tugas: &Tugas) -> Result<Gambar, Batal> {
    let mut c = webp::WebPDecoderConfig::new().map_err(|()| Batal::Rusak)?;
    if unsafe { webp::WebPGetFeatures(isi.as_ptr(), isi.len(), &mut c.input) } != webp::VP8StatusCode::VP8_STATUS_OK { return Err(Batal::Rusak); }
    let (lebar, tinggi, beralfa) = (c.input.width as usize, c.input.height as usize, c.input.has_alpha != 0);
    // jenis 2 berarti tanpa susut; yang susut dibongkar per baris
    if lebar * tinggi > if c.input.format == 2 { BATAS_TAMPUNG } else { 4 * BATAS_TAMPUNG } { return Err(Batal::Node); } // WebP yang besar
    let cari = |n: &[u8]| potongan_riff(isi).find(|p| p.0 == n).map(|p| p.1);
    let (arah, icc) = (Arah::baru(cari(b"EXIF").and_then(arah_blok).unwrap_or(1)), periksa_icc(cari(b"ICCP").unwrap_or_default().to_vec(), false)?);
    let (l, t) = tugas.ukuran(arah, lebar, tinggi)?;
    if tugas.webp && (l, t) == (lebar, tinggi) && !arah.ada() && isi.len() as f64 <= tugas.s.utuh * (lebar * tinggi) as f64 && cari(b"EXIF").is_none() && cari(b"XMP ").is_none() { return Err(Batal::Utuh); }
    if beralfa && l * t > BATAS_ALFA { return Err(Batal::Node); }
    let mut y = Bidang::baru(l, t, 0);
    let mut uv = [Bidang::baru(l.div_ceil(2), t.div_ceil(2), 0), Bidang::baru(l.div_ceil(2), t.div_ceil(2), 0)];
    let mut a = beralfa.then(|| Bidang::baru(l, t, 0));
    // libwebp mengecilkan sendiri sambil membongkar, jadi ukuran penuhnya tidak pernah ada di RAM
    if (l, t) != (lebar, tinggi) { (c.options.use_scaling, c.options.scaled_width, c.options.scaled_height) = (1, l as c_int, t as c_int); }
    c.output.colorspace = if beralfa { webp::WEBP_CSP_MODE::MODE_YUVA } else { webp::WEBP_CSP_MODE::MODE_YUV };
    c.output.is_external_memory = 1;
    let mut k: webp::WebPYUVABuffer = unsafe { zeroed() };
    (k.y, k.y_stride, k.y_size) = (y.isi.as_mut_ptr(), y.langkah as c_int, y.isi.len());
    (k.u, k.u_stride, k.u_size) = (uv[0].isi.as_mut_ptr(), uv[0].langkah as c_int, uv[0].isi.len());
    (k.v, k.v_stride, k.v_size) = (uv[1].isi.as_mut_ptr(), uv[1].langkah as c_int, uv[1].isi.len());
    if let Some(a) = &mut a { (k.a, k.a_stride, k.a_size) = (a.isi.as_mut_ptr(), a.langkah as c_int, a.isi.len()); }
    c.output.u.YUVA = k;
    if unsafe { webp::WebPDecode(isi.as_ptr(), isi.len(), &mut c) } != webp::VP8StatusCode::VP8_STATUS_OK { return Err(Batal::Rusak); }
    a = a.take().filter(|a| a.isi.chunks_exact(a.langkah).take(a.tinggi).any(|b| b[..a.lebar].iter().any(|&x| x != 255)));
    // JPEG tidak mengenal tembus pandang: libvips meletakkannya di atas hitam
    if !tugas.webp && let Some(a) = a.take() { atas_hitam(&mut y, &mut uv, &a); }
    let rentang = if tugas.webp { [TETAP; 2] } else { KE_JPEG };
    let selesai = |mut b: Bidang, kali: usize, r: Rentang| {
        if r != TETAP { for i in 0..b.tinggi { hitung::rentang(b.baris(i), r); } }
        if arah.datar || arah.tegak {
            let mut p = Tampung::baru(Sumbu::baru(l, l, (1, kali), kali, arah.datar), Sumbu::baru(t, t, (1, kali), kali, arah.tegak), 1, TETAP);
            for i in 0..b.tinggi { unsafe { b.baris(i).as_ptr().copy_to_nonoverlapping(p.tempat(0), b.lebar); } p.maju(1); }
            b = p.selesai();
        }
        arah.pasang(b)
    };
    let [u, v] = uv;
    Ok(Gambar { terang: selesai(y, 1, rentang[0]), warna: Some([selesai(u, 2, rentang[1]), selesai(v, 2, rentang[1])]), tembus: a.map(|a| selesai(a, 1, TETAP)), icc })
}

/// Menempelkan gambar tembus pandang di atas hitam, masih di rentang WebP.
fn atas_hitam(y: &mut Bidang, uv: &mut [Bidang; 2], a: &Bidang) {
    for i in 0..a.tinggi { for (y, &a) in y.baris(i).iter_mut().zip(&a.isi[i * a.langkah..][..a.lebar]) { *y = (16 + ((*y as i32 - 16) * a as i32 + 127) / 255) as u8; } }
    for i in 0..uv[0].tinggi {
        for x in 0..uv[0].lebar {
            let ambil = |x: usize, y: usize| a.isi[y.min(a.tinggi - 1) * a.langkah + x.min(a.lebar - 1)] as i32;
            let rata = ambil(2 * x, 2 * i) + ambil(2 * x + 1, 2 * i) + ambil(2 * x, 2 * i + 1) + ambil(2 * x + 1, 2 * i + 1);
            for b in uv.iter_mut() { let c = &mut b.baris(i)[x]; *c = (128 + (*c as i32 - 128) * rata / 1020) as u8; }
        }
    }
}

// ---------- PNG ----------

struct Png<'a> { isi: &'a [u8], data: usize, lebar: usize, tinggi: usize, dalam: usize, warna: u8, palet: Vec<[u8; 4]>, kunci: Option<[u16; 3]>, arah: u8, icc: Vec<u8> }

/// Potongan PNG mulai dari letak `i`: nama, isi, dan letak potongan sesudahnya.
fn potongan_png(b: &[u8], i: usize) -> Option<(&[u8], &[u8], usize)> {
    let n = be32(b, i)?;
    Some((b.get(i + 4..i + 8)?, b.get(i + 8..i + 8 + n)?, i + 12 + n))
}
fn inflate(b: &[u8], paling: usize) -> Option<Vec<u8>> {
    let mut h = Vec::with_capacity(paling);
    flate2::Decompress::new(true).decompress_vec(b, &mut h, flate2::FlushDecompress::Finish).ok().filter(|s| *s == flate2::Status::StreamEnd)?;
    Some(h)
}

impl Png<'_> {
    fn buka(b: &[u8]) -> Result<Png<'_>, Batal> {
        let Some((b"IHDR", k @ &[_, _, _, _, _, _, _, _, _, _, 0, 0, jalin], mut i)) = potongan_png(b, 8) else { return Err(Batal::Rusak) };
        let mut p = Png { isi: b, data: 0, lebar: be32(k, 0).unwrap_or(0), tinggi: be32(k, 4).unwrap_or(0), dalam: k[8] as usize, warna: k[9], palet: Vec::new(), kunci: None, arah: 1, icc: Vec::new() };
        if !(1..=65535).contains(&p.lebar) || !(1..=65535).contains(&p.tinggi) || p.lebar * p.tinggi > BATAS_TITIK { return Err(Batal::Rusak); }
        if !matches!((p.warna, p.dalam), (0, 1 | 2 | 4 | 8 | 16) | (3, 1 | 2 | 4 | 8) | (2 | 4 | 6, 8 | 16)) { return Err(Batal::Rusak); }
        if jalin != 0 { return Err(Batal::Node); } // PNG berjalin
        loop {
            let (nama, isi, lanjut) = potongan_png(b, i).ok_or(Batal::Rusak)?;
            match nama {
                b"IDAT" => { p.data = i; return if p.warna == 3 && p.palet.is_empty() { Err(Batal::Rusak) } else { Ok(p) }; }
                b"IEND" => return Err(Batal::Rusak),
                b"PLTE" => p.palet = isi.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect(),
                b"tRNS" if p.warna == 3 => for (c, &a) in p.palet.iter_mut().zip(isi) { c[3] = a; },
                b"tRNS" if p.warna < 3 => { let x: Vec<u16> = isi.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect(); p.kunci = match x[..] { [a] => Some([a; 3]), [a, b, c] => Some([a, b, c]), _ => None }; }
                b"eXIf" => p.arah = arah_blok(isi).unwrap_or(1),
                b"iCCP" => if let Some(n) = isi.iter().position(|&x| x == 0) { p.icc = isi.get(n + 2..).and_then(|z| inflate(z, 1 << 20)).unwrap_or_default(); },
                _ => {}
            }
            i = lanjut;
        }
    }
    /// Menjabarkan satu baris yang sudah lurus menjadi RGBA 8 bit. `false` kalau ada yang tembus pandang.
    fn jabarkan(&self, b: &[u8], ke: &mut [u8]) -> bool {
        match (self.warna, self.dalam, self.kunci) {
            (6, 8, _) => { ke.copy_from_slice(b); return b.chunks_exact(4).fold(255, |a, c| a & c[3]) == 255; }
            (2, 8, None) => { for (k, c) in ke.chunks_exact_mut(4).zip(b.chunks_exact(3)) { k.copy_from_slice(&[c[0], c[1], c[2], 255]); } return true; }
            _ => {}
        }
        let mut padat = 255;
        let nilai = |i: usize| -> u16 {
            match self.dalam { 16 => u16::from_be_bytes([b[i * 2], b[i * 2 + 1]]), 8 => b[i] as u16, d => (b[i * d / 8] >> (8 - d - i * d % 8)) as u16 & ((1 << d) - 1) }
        };
        let (turun, kali) = if self.dalam == 16 { (8, 1) } else if self.dalam < 8 { (0, 255 / ((1 << self.dalam) - 1)) } else { (0, 1) };
        let delapan = |x: u16| ((x >> turun) * kali) as u8;
        for (x, k) in ke.chunks_exact_mut(4).enumerate() {
            let c: [u8; 4] = match self.warna {
                3 => self.palet.get(nilai(x) as usize).copied().unwrap_or([0, 0, 0, 255]),
                0 => { let v = nilai(x); let g = delapan(v); [g, g, g, if self.kunci.is_some_and(|k| k[0] == v) { 0 } else { 255 }] }
                4 => { let g = delapan(nilai(x * 2)); [g, g, g, delapan(nilai(x * 2 + 1))] }
                2 => { let v = [nilai(x * 3), nilai(x * 3 + 1), nilai(x * 3 + 2)]; let [r, g, b] = v.map(delapan); [r, g, b, if self.kunci == Some(v) { 0 } else { 255 }] }
                _ => [delapan(nilai(x * 4)), delapan(nilai(x * 4 + 1)), delapan(nilai(x * 4 + 2)), delapan(nilai(x * 4 + 3))],
            };
            padat &= c[3];
            k.copy_from_slice(&c);
        }
        padat == 255
    }
}

/// Mengembalikan baris PNG yang disaring terhadap tetangganya ke nilai aslinya. `n` byte per titik.
fn luruskan(saring: u8, b: &mut [u8], atas: &[u8], n: usize) -> bool {
    match n { 1 => lurus::<1>(saring, b, atas), 2 => lurus::<2>(saring, b, atas), 3 => lurus::<3>(saring, b, atas), 4 => lurus::<4>(saring, b, atas), 6 => lurus::<6>(saring, b, atas), _ => lurus::<8>(saring, b, atas) }
}
/// Semua byte satu titik dihitung bersamaan dalam larik berukuran tetap, supaya kompilator menjadikannya satu perintah SIMD.
fn lurus<const N: usize>(saring: u8, b: &mut [u8], atas: &[u8]) -> bool {
    let (mut kiri, mut serong) = ([0i16; N], [0i16; N]);
    let mut jalan = |ramal: fn(i16, i16, i16) -> i16| for (b, t) in b.chunks_exact_mut(N).zip(atas.chunks_exact(N)) {
        let t: [i16; N] = std::array::from_fn(|k| t[k] as i16);
        kiri = std::array::from_fn(|k| (b[k] as i16 + ramal(kiri[k], t[k], serong[k])) & 255);
        for k in 0..N { b[k] = kiri[k] as u8; }
        serong = t;
    };
    match saring {
        0 => {}
        1 => jalan(|a, _, _| a),
        2 => for (x, a) in b.iter_mut().zip(atas) { *x = x.wrapping_add(*a); },
        3 => jalan(|a, t, _| (a + t) >> 1),
        4 => jalan(|a, t, c| {
            let (pa, pb, pc) = ((t - c).abs(), (a - c).abs(), (a + t - 2 * c).abs());
            let lain = if pb <= pc { t } else { c };
            if pa <= pb && pa <= pc { a } else { lain }
        }),
        _ => return false,
    }
    true
}

fn baca_png(isi: &[u8], tugas: &Tugas) -> Result<Gambar, Batal> {
    if !tugas.webp && !tugas.s.png_ke_jpeg { return Err(Batal::Node); } // PNG untuk peminta tanpa WebP
    let mut p = Png::buka(isi)?;
    p.icc = periksa_icc(take(&mut p.icc), matches!(p.warna, 0 | 4))?;
    // Kebanyakan PNG berkanal alfa sebenarnya padat. Jadi dicoba dulu tanpa alfa, dan diulang begitu ada titik yang tembus pandang.
    match bongkar_png(&p, tugas, false)? {
        Some(g) => Ok(g),
        None if tugas.webp => bongkar_png(&p, tugas, true)?.ok_or(Batal::Rusak),
        None => Err(Batal::Node), // PNG tembus pandang untuk peminta tanpa WebP
    }
}

/// `None` kalau dikerjakan tanpa alfa padahal ternyata ada titik yang tembus pandang.
fn bongkar_png(p: &Png, tugas: &Tugas, alfa: bool) -> Result<Option<Gambar>, Batal> {
    let arah = Arah::baru(p.arah);
    let (l, t) = tugas.ukuran(arah, p.lebar, p.tinggi)?;
    if alfa && l * t > BATAS_ALFA { return Err(Batal::Node); }
    let tampung = |kali: usize, r: Rentang| Tampung::baru(Sumbu::baru(p.lebar, l, (1, 1), kali, arah.datar), Sumbu::baru(p.tinggi, t, (1, 1), kali, arah.tegak), 1, r);
    // dengan alfa, warnanya baru boleh diubah rentangnya setelah dibagi lagi dengan alfanya
    let rentang = if tugas.webp && !alfa { KE_WEBP } else { [TETAP; 2] };
    let mut bidang = vec![tampung(1, rentang[0]), tampung(2, rentang[1]), tampung(2, rentang[1])];
    if alfa { bidang.extend([tampung(1, TETAP), tampung(2, TETAP)]); }
    let titik = p.dalam * match p.warna { 2 => 3, 4 => 2, 6 => 4, _ => 1 };
    let n = (p.lebar * titik).div_ceil(8);
    let (mut kini, mut atas, mut rgba) = (vec![0u8; n + 1], vec![0u8; n + 1], vec![0u8; p.lebar * 4]);
    let mut z = flate2::Decompress::new(true);
    let (mut sisa, mut lanjut): (&[u8], usize) = (&[], p.data);
    for _ in 0..p.tinggi {
        if Instant::now() > tugas.batas { return Err(Batal::Rusak); }
        let mut ada = 0;
        while ada < n + 1 {
            if sisa.is_empty() {
                let Some((b"IDAT", d, k)) = potongan_png(p.isi, lanjut) else { return Err(Batal::Rusak) };
                (sisa, lanjut) = (d, k);
                continue;
            }
            let (a, b) = (z.total_in(), z.total_out());
            let r = z.decompress(sisa, &mut kini[ada..], flate2::FlushDecompress::None).map_err(|_| Batal::Rusak)?;
            sisa = &sisa[(z.total_in() - a) as usize..];
            ada += (z.total_out() - b) as usize;
            if r == flate2::Status::StreamEnd && ada < n + 1 { return Err(Batal::Rusak); }
        }
        let saring = kini[0];
        if !luruskan(saring, &mut kini[1..], &atas[1..], (titik / 8).max(1)) { return Err(Batal::Rusak); }
        if !p.jabarkan(&kini[1..], &mut rgba) && !alfa { return Ok(None); }
        // SAFETY: tempat() menunjuk satu baris penuh, paling sedikit selebar gambar asalnya
        let mut b = bidang.iter_mut().map(|b| unsafe { std::slice::from_raw_parts_mut(b.tempat(0), p.lebar) });
        if let (Some(y), Some(cb), Some(cr)) = (b.next(), b.next(), b.next()) {
            ke_ycc(&rgba, y, cb, cr);
            if let (Some(a), Some(aw)) = (b.next(), b.next()) { kalikan_alfa(&rgba, [y, cb, cr, a, aw]); }
        }
        bidang.iter_mut().for_each(|b| b.maju(1));
        swap(&mut kini, &mut atas);
    }
    let mut b = bidang.into_iter().map(|b| b.selesai());
    let (Some(mut y), Some(mut u), Some(mut v), a, aw) = (b.next(), b.next(), b.next(), b.next(), b.next()) else { return Err(Batal::Rusak) };
    if let (Some(a), Some(aw)) = (&a, &aw) {
        let bagi = |b: &mut Bidang, a: &Bidang, tengah: i32, r: Rentang| for (c, &a) in b.isi.iter_mut().zip(&a.isi) {
            let x = if a == 0 { tengah } else { (tengah + (*c as i32 - tengah) * 255 / a as i32).clamp(0, 255) };
            *c = (x as f64 * r.kali + r.tambah + 0.5) as u8;
        };
        bagi(&mut y, a, 0, KE_WEBP[0]);
        bagi(&mut u, aw, 128, KE_WEBP[1]);
        bagi(&mut v, aw, 128, KE_WEBP[1]);
    }
    let abu = matches!(p.warna, 0 | 4) && !tugas.webp;
    Ok(Some(Gambar { terang: arah.pasang(y), warna: (!abu).then(|| [arah.pasang(u), arah.pasang(v)]), tembus: a.map(|a| arah.pasang(a)), icc: p.icc.clone() }))
}

/// Satu baris RGBA ke Y, Cb, Cr rentang penuh seperti JPEG.
fn ke_ycc(rgba: &[u8], y: &mut [u8], cb: &mut [u8], cr: &mut [u8]) {
    for (((c, y), cb), cr) in rgba.chunks_exact(4).zip(y).zip(cb).zip(cr) {
        let (r, g, b) = (c[0] as i32, c[1] as i32, c[2] as i32);
        *y = ((19595 * r + 38470 * g + 7471 * b + 32768) >> 16) as u8;
        *cb = ((-11059 * r - 21709 * g + 32768 * b + 8421375) >> 16) as u8;
        *cr = ((32768 * r - 27439 * g - 5329 * b + 8421375) >> 16) as u8;
    }
}
/// Mengalikan terang dan warna satu baris dengan alfanya sebelum dikecilkan. Alfanya sendiri disalin untuk terang dan untuk warna.
fn kalikan_alfa(rgba: &[u8], [y, cb, cr, alfa, alfa_warna]: [&mut [u8]; 5]) {
    for (i, c) in rgba.chunks_exact(4).enumerate() {
        let a = c[3] as i32;
        y[i] = ((y[i] as i32 * a + 127) / 255) as u8;
        cb[i] = (128 + (cb[i] as i32 - 128) * a / 255) as u8;
        cr[i] = (128 + (cr[i] as i32 - 128) * a / 255) as u8;
        (alfa[i], alfa_warna[i]) = (c[3], c[3]);
    }
}

// ---------- menulis ----------

extern "C" fn tampung(isi: *const u8, n: usize, ke: *mut c_void) -> c_int {
    // SAFETY: `ke` selalu Vec yang dititipkan tulis_webp atau tulis_jpeg
    unsafe { (*ke.cast::<Vec<u8>>()).extend_from_slice(std::slice::from_raw_parts(isi, n)); }
    1
}
extern "C" fn tampung_webp(isi: *const u8, n: usize, p: *const webp::WebPPicture) -> c_int { tampung(isi, n, unsafe { (*p).custom_ptr }) }

extern "C" fn lanjut_webp(_: c_int, p: *const webp::WebPPicture) -> c_int { (habis(unsafe { (*p).user_data }) == 0) as c_int }

fn tulis_webp(mut g: Gambar, mutu: u8, tugas: &Tugas) -> Option<Vec<u8>> {
    let (lebar, tinggi) = (g.terang.lebar, g.terang.tinggi);
    let mut c = webp::WebPConfig::new_with_preset(webp::WebPPreset::WEBP_PRESET_DEFAULT, mutu as f32).ok()?;
    c.method = tugas.s.usaha;
    let mut uv = g.warna.take().unwrap_or_else(|| [Bidang::baru(lebar.div_ceil(2), tinggi.div_ceil(2), 128), Bidang::baru(lebar.div_ceil(2), tinggi.div_ceil(2), 128)]);
    let mut hasil: Vec<u8> = Vec::with_capacity(lebar * tinggi / 8 + 1024);
    let mut p = webp::WebPPicture::new().ok()?;
    (p.width, p.height) = (lebar as c_int, tinggi as c_int);
    (p.y, p.y_stride) = (g.terang.isi.as_mut_ptr(), g.terang.langkah as c_int);
    (p.u, p.v, p.uv_stride) = (uv[0].isi.as_mut_ptr(), uv[1].isi.as_mut_ptr(), uv[0].langkah as c_int);
    if let Some(a) = &mut g.tembus { (p.a, p.a_stride, p.colorspace) = (a.isi.as_mut_ptr(), a.langkah as c_int, webp::WebPEncCSP::WEBP_YUV420A); }
    p.writer = Some(tampung_webp);
    p.custom_ptr = (&raw mut hasil).cast();
    p.progress_hook = Some(lanjut_webp);
    p.user_data = (&raw const tugas.batas).cast_mut().cast();
    if unsafe { webp::WebPEncode(&c, &mut p) } == 0 { return None; }
    Some(if g.icc.is_empty() { hasil } else { sisipkan_icc(&hasil, &g.icc, lebar, tinggi, g.tembus.is_some()) })
}

/// Membungkus ulang WebP dengan kepala VP8X supaya bisa membawa profil warna.
fn sisipkan_icc(b: &[u8], icc: &[u8], lebar: usize, tinggi: usize, tembus: bool) -> Vec<u8> {
    let mut h = Vec::with_capacity(b.len() + icc.len() + 64);
    h.extend_from_slice(b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0");
    h.extend_from_slice(&[0x20 | if tembus { 0x10 } else { 0 }, 0, 0, 0]);
    for n in [lebar - 1, tinggi - 1] { h.extend_from_slice(&(n as u32).to_le_bytes()[..3]); }
    for (nama, isi) in std::iter::once((&b"ICCP"[..], icc)).chain(potongan_riff(b).filter(|p| p.0 != b"VP8X")) {
        h.extend_from_slice(nama);
        h.extend_from_slice(&(isi.len() as u32).to_le_bytes());
        h.extend_from_slice(isi);
        if isi.len() % 2 == 1 { h.push(0); }
    }
    let n = (h.len() - 8) as u32;
    h[4..8].copy_from_slice(&n.to_le_bytes());
    h
}

fn tulis_jpeg(mut g: Gambar, mutu: u8, s: &Setelan) -> Option<Vec<u8>> {
    // sharp memakai trellis, yang membuang rincian halus dengan ongkos belasan kali lipat. Tanpa trellis, mutu yang sedikit lebih rendah
    // memberi ukuran berkas dan kemiripan yang sama dengan mutu yang diminta.
    let mutu = mutu as i32 - ((100 - mutu.min(100) as i32) * 7 / 25).min(9);
    let (lebar, tinggi) = (g.terang.lebar, g.terang.tinggi);
    let mut hasil: Vec<u8> = Vec::with_capacity(lebar * tinggi / 6 + 1024);
    g.terang.ganjal();
    g.warna.iter_mut().flatten().for_each(Bidang::ganjal);
    let bidang: Vec<BidangC> = std::iter::once(&g.terang).chain(g.warna.iter().flatten()).map(|b| BidangC { isi: b.isi.as_ptr(), langkah: b.langkah as c_int }).collect();
    // SAFETY: tiap bidang diganjal ke kelipatan 16, cukup untuk satu MCU penuh di tepinya
    let jadi = unsafe { azn_jpeg_tulis(bidang.as_ptr(), bidang.len() as c_int, lebar as c_int, tinggi as c_int, mutu.max(1), s.tabel, s.huffman as c_int, g.icc.as_ptr(), g.icc.len(), tampung, (&raw mut hasil).cast()) };
    (jadi != 0).then_some(hasil)
}

#[cfg(test)]
mod uji {
    use super::*;
    use std::io::Write;
    /// Nilai terang dan warna di satu tempat (0..1): halus, dan berbeda di keempat sudutnya supaya arah yang terbalik langsung ketahuan.
    fn nilai(x: f64, y: f64) -> [f64; 3] { [40.0 + 120.0 * x + 60.0 * y, 90.0 + 70.0 * y, 170.0 - 80.0 * x] }
    fn bidang(lebar: usize, tinggi: usize, k: usize) -> Bidang {
        let mut b = Bidang::baru(lebar, tinggi, 0);
        for y in 0..tinggi { for x in 0..lebar { b.baris(y)[x] = nilai((x as f64 + 0.5) / lebar as f64, (y as f64 + 0.5) / tinggi as f64)[k].round() as u8; } }
        b
    }
    fn contoh(lebar: usize, tinggi: usize) -> Gambar {
        Gambar { terang: bidang(lebar, tinggi, 0), warna: Some([1, 2].map(|k| bidang(lebar.div_ceil(2), tinggi.div_ceil(2), k))), tembus: None, icc: Vec::new() }
    }
    fn jpeg(lebar: usize, tinggi: usize) -> Vec<u8> { tulis_jpeg(contoh(lebar, tinggi), 100, &Setelan::default()).unwrap() }
    /// Menyelipkan EXIF berisi arah saja tepat setelah SOI.
    fn berarah(b: &[u8], arah: u8) -> Vec<u8> { [&b[..2], b"\xff\xe1\0\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0", &[arah, 0, 0, 0, 0, 0, 0], &b[2..]].concat() }
    fn png(lebar: usize, tinggi: usize, alfa: impl Fn(usize, usize) -> u8) -> Vec<u8> {
        let mut data = Vec::new();
        for y in 0..tinggi {
            data.push(0);
            for x in 0..lebar { let a = (x * 255 / lebar) as u8; data.extend([a, (y * 255 / tinggi) as u8, 128, alfa(x, y)]); }
        }
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        let z = z.write_all(&data).and_then(|()| z.finish()).unwrap();
        let mut h = b"\x89PNG\r\n\x1a\n".to_vec();
        let kepala = [&(lebar as u32).to_be_bytes()[..], &(tinggi as u32).to_be_bytes(), &[8, 6, 0, 0, 0]].concat();
        for (n, d) in [(b"IHDR", &kepala), (b"IDAT", &z), (b"IEND", &Vec::new())] { h.extend((d.len() as u32).to_be_bytes()); h.extend_from_slice(n); h.extend_from_slice(d); h.extend([0; 4]); }
        h
    }
    fn baru(h: Hasil) -> (Vec<u8>, &'static str) { match h { Hasil::Baru(b, j) => (b, j), Hasil::Asal(j, _) => panic!("asal {j}"), Hasil::Tolak(n, x) => panic!("tolak {n} {x}"), Hasil::Node => panic!("node") } }
    /// Membaca hasil kembali ke rentang JPEG tanpa mengecilkannya.
    fn baca(b: &[u8]) -> Gambar {
        let s = Setelan::default();
        let t = Tugas { lebar: usize::MAX, webp: false, s: &s, batas: Instant::now() + BATAS_WAKTU };
        match kenali(b) { Some(JPEG) => baca_jpeg(b, &t), Some(WEBP) => baca_webp(b, &t), _ => Err(Batal::Rusak) }.unwrap_or_else(|_| panic!("hasilnya tidak terbaca"))
    }
    /// Beda terbesar terhadap contoh yang diputar menurut `arah`.
    fn beda(g: &Gambar, arah: u8) -> f64 {
        let a = Arah::baru(arah);
        let mut paling: f64 = 0.0;
        for (k, b) in std::iter::once(&g.terang).chain(g.warna.iter().flatten()).enumerate() {
            for y in 0..b.tinggi { for x in 0..b.lebar {
                let (u, v) = ((x as f64 + 0.5) / b.lebar as f64, (y as f64 + 0.5) / b.tinggi as f64);
                let (u, v) = if a.tukar { (v, u) } else { (u, v) };
                paling = paling.max((nilai(if a.datar { 1.0 - u } else { u }, if a.tegak { 1.0 - v } else { v })[k] - b.isi[y * b.langkah + x] as f64).abs());
            } }
        }
        paling
    }
    #[test]
    fn mengenali() {
        for (b, j) in [(&b"\xff\xd8\xff\xe0"[..], Some(JPEG)), (b"GIF89a", Some(GIF)), (b"RIFF\x01\x02\x03\x04WEBPVP8 ", Some(WEBP)), (b"<svg xmlns=", Some(SVG)), (b"%PDF-1.4", Some(PDF)), (b"\0\0\0\x10ftypavif\0\0\0\0", Some(AVIF)), (b"<!--ftypavif--> ", None), (b"halo", None), (b"", None)] { assert_eq!(kenali(b), j, "{b:?}"); }
        let s = Setelan::default();
        assert!(matches!(olah(b"<svg/>", 640, 75, true, &s), Hasil::Tolak(400, _)));
        assert!(matches!(olah(b"<svg/>", 640, 75, true, &Setelan { svg: true, ..s }), Hasil::Asal(SVG, false)));
        assert!(matches!(olah(b"BM------", 640, 75, true, &s), Hasil::Asal("image/bmp", false)));
        assert!(matches!(olah(b"\xff\xd8\xff\xe0rusak", 640, 75, true, &s), Hasil::Asal(JPEG, true)));
        assert!(matches!(olah(b"GIF89a\x01\0\x01\0\0\0\0\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0\x3b", 640, 75, true, &s), Hasil::Node));
    }
    #[test]
    fn arah_dari_exif() {
        let blok = |jenis: u8, banyak: u8, isi: [u8; 4]| [&b"II*\0\x08\0\0\0\x01\0\x12\x01"[..], &[jenis, 0, banyak, 0, 0, 0], &isi].concat();
        assert_eq!(arah_exif(&blok(3, 1, [6, 0, 0, 0])), Some(6));
        assert_eq!(arah_exif(&blok(1, 1, [8, 0, 0, 0])), Some(8));
        for b in [blok(3, 1, [9, 0, 0, 0]), blok(3, 1, [0, 0, 0, 0]), blok(2, 1, [6, 0, 0, 0]), blok(3, 0, [6, 0, 0, 0]), blok(3, 9, [200, 0, 0, 0]), b"II+\0\x08\0\0\0".to_vec(), Vec::new()] { assert_eq!(arah_exif(&b), None); }
        let mut b = berarah(&jpeg(16, 16), 5);
        assert_eq!(penanda_jpeg(&b).0, 5);
        // SOF0 dijadikan SOF9 (aritmetika)
        let i = b.windows(2).position(|x| x == b"\xff\xc0").unwrap();
        b[i + 1] = 0xc9;
        assert!(matches!(olah(&b, 640, 75, true, &Setelan::default()), Hasil::Node));
    }
    #[test]
    fn ukuran_hasil() {
        for (a, b) in [((1200, 800, 640), (640, 427)), ((600, 400, 1600), (600, 400)), ((5000, 10, 100), (100, 1)), ((803, 803, 400), (400, 400))] { assert_eq!(ukuran(a.0, a.1, a.2), b); }
    }
    #[test]
    fn bidang_rata_tetap_rata() {
        for (asal, hasil) in [(100, 100), (100, 37), (333, 32), (17, 16), (5, 3), (900, 1)] {
            for (r, harap) in [(TETAP, 200), (KE_WEBP[0], 188), (KE_JPEG[1], 210)] {
                for balik in [false, true] {
                    let mut t = Tampung::baru(Sumbu::baru(asal, hasil, (1, 1), 1, balik), Sumbu::baru(asal, hasil, (1, 1), 1, balik), 1, r);
                    for _ in 0..asal { unsafe { t.tempat(0).write_bytes(200, asal.next_multiple_of(16)); } t.maju(1); }
                    let b = t.selesai();
                    assert!((0..hasil).all(|y| b.isi[y * b.langkah..][..hasil].iter().all(|&x| x == harap)), "{asal} ke {hasil}");
                }
            }
        }
    }
    #[test]
    fn semua_arah_dan_format() {
        let s = Setelan { usaha: 4, ..Setelan::default() };
        for (lebar, tinggi) in [(301, 203), (640, 480)] {
            let asal = jpeg(lebar, tinggi);
            for arah in 1..=8 {
                let asal = berarah(&asal, arah);
                for minta in [96, 150, 2000] {
                    for webp in [true, false] {
                        let (b, jenis) = baru(olah(&asal, minta, 95, webp, &s));
                        assert_eq!(jenis, if webp { WEBP } else { JPEG });
                        let g = baca(&b);
                        let (l, t) = if arah > 4 { (tinggi, lebar) } else { (lebar, tinggi) };
                        assert_eq!((g.terang.lebar, g.terang.tinggi), ukuran(l, t, minta));
                        assert!(beda(&g, arah) < 9.0, "{lebar}x{tinggi} arah {arah} lebar {minta} webp {webp}: beda {}", beda(&g, arah));
                    }
                }
            }
        }
    }
    #[test]
    fn dari_webp() {
        let s = Setelan { usaha: 4, ..Setelan::default() };
        let (asal, _) = baru(olah(&jpeg(500, 300), 2000, 100, true, &s));
        for minta in [128, 2000] { for webp in [true, false] { assert!(beda(&baca(&baru(olah(&asal, minta, 95, webp, &s)).0), 1) < 9.0, "{minta} {webp}"); } }
        assert!(matches!(olah(&asal, 2000, 75, true, &Setelan { utuh: 9.0, ..s }), Hasil::Asal(WEBP, false)));
        assert!(matches!(olah(&asal, 256, 75, true, &Setelan { utuh: 9.0, ..s }), Hasil::Baru(..)));
        assert!(matches!(olah(&asal[..asal.len() / 2], 256, 75, true, &s), Hasil::Asal(WEBP, true)));
    }
    #[test]
    fn dari_png() {
        let s = Setelan::default();
        let (padat, tembus) = (png(200, 120, |_, _| 255), png(200, 120, |x, _| if x < 100 { 0 } else { 255 }));
        let g = baca(&baru(olah(&padat, 100, 90, true, &s)).0);
        // kiri atas (0, 0, 128) hampir hitam kebiruan, kanan bawah (255, 255, 128) kuning
        assert!(g.terang.isi[0] < 30 && g.terang.isi[59 * g.terang.langkah + 99] > 225);
        let (b, _) = baru(olah(&tembus, 100, 90, true, &s));
        let mut c = webp::WebPDecoderConfig::new().unwrap();
        assert!(unsafe { webp::WebPGetFeatures(b.as_ptr(), b.len(), &mut c.input) } == webp::VP8StatusCode::VP8_STATUS_OK && c.input.has_alpha == 1);
        let luas = |alfa: u8| olah(&png(2100, 2000, move |_, _| alfa), 3840, 75, true, &s);
        assert!(matches!(luas(9), Hasil::Node) && matches!(luas(255), Hasil::Baru(..)), "hasil bening yang luas diserahkan ke Node");
        assert!(matches!(olah(&padat, 100, 90, false, &s), Hasil::Node) && matches!(olah(&tembus, 100, 90, false, &Setelan { png_ke_jpeg: true, ..s }), Hasil::Node));
        assert!(matches!(olah(&padat, 100, 90, false, &Setelan { png_ke_jpeg: true, ..s }), Hasil::Baru(_, JPEG)));
        assert!(matches!(olah(&padat[..padat.len() / 2], 100, 90, true, &s), Hasil::Asal(PNG, true)));
    }
    #[test]
    fn berhenti_kalau_waktunya_habis() {
        let s = Setelan { png_ke_jpeg: true, ..Setelan::default() };
        let t = Tugas { lebar: 100, webp: true, s: &s, batas: Instant::now() };
        assert!(matches!(baca_jpeg(&jpeg(300, 200), &t), Err(Batal::Rusak)));
        assert!(matches!(baca_png(&png(300, 200, |_, _| 255), &t), Err(Batal::Rusak)));
        assert!(tulis_webp(contoh(300, 200), 75, &t).is_none());
    }
    #[test]
    fn profil_ikut_dikirim() {
        // profil RGB tanpa kurva apa pun tidak bisa dipastikan sRGB, jadi harus dibawa
        let mut icc = vec![0u8; 201];
        icc[16..20].copy_from_slice(b"RGB ");
        let g = |b: &[u8]| [&b[..2], &[0xff, 0xe2, 0, 201 + 16], b"ICC_PROFILE\0\x01\x01", &icc, &b[2..]].concat();
        let asal = g(&jpeg(64, 48));
        let (w, _) = baru(olah(&asal, 32, 75, true, &Setelan::default()));
        assert_eq!(potongan_riff(&w).find(|p| p.0 == b"ICCP").map(|p| p.1), Some(&icc[..]));
        assert_eq!((baca(&w).terang.lebar, baca(&w).terang.tinggi), (32, 24));
        assert_eq!(penanda_jpeg(&baru(olah(&asal, 32, 75, false, &Setelan::default())).0).1, icc);
    }
    #[cfg(target_arch = "aarch64")]
    #[test]
    fn neon_sama_dengan_polos() {
        let mut benih = 12345u64;
        let mut acak = move || { benih ^= benih << 13; benih ^= benih >> 7; benih ^= benih << 17; benih };
        for _ in 0..200 {
            let (lebar, n, k) = (1 + acak() as usize % 300, 1 + acak() as usize % 20, 4 * (1 + acak() as usize % 5));
            let penuh = lebar.next_multiple_of(16);
            let baris: Vec<Vec<u8>> = (0..n).map(|_| (0..penuh).map(|_| acak() as u8).collect()).collect();
            let alamat: Vec<*const u8> = baris.iter().map(|b| b.as_ptr()).collect();
            let bobot: Vec<i16> = (0..n).map(|_| acak() as i16 / n as i16).collect();
            let (mut a, mut b) = (vec![0i16; penuh + k], vec![0i16; penuh + k]);
            unsafe { polos::tegak(&alamat, &bobot, lebar, a.as_mut_ptr()); neon::tegak(&alamat, &bobot, lebar, b.as_mut_ptr()); }
            assert_eq!(a, b);
            let awal: Vec<u32> = (0..lebar).map(|_| (acak() as usize % penuh) as u32).collect();
            let bobot: Vec<i16> = (0..lebar * k).map(|_| acak() as i16 / k as i16).collect();
            let (mut c, mut d, bulat) = (vec![0u8; lebar], vec![0u8; lebar], acak() as i32 >> 6);
            unsafe { polos::datar(a.as_ptr(), &awal, &bobot, k, bulat, &mut c); neon::datar(a.as_ptr(), &awal, &bobot, k, bulat, &mut d); }
            assert_eq!(c, d);
        }
        let asal: Vec<u8> = (0..=255).chain(0..40).collect();
        for r in KE_WEBP.into_iter().chain(KE_JPEG) { let (mut a, mut b) = (asal.clone(), asal.clone()); polos::rentang(&mut a, r); neon::rentang(&mut b, r); assert_eq!(a, b); }
    }
}
