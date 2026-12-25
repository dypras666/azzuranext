//! Sidik isi halaman Next yang tidak berubah kalau isinya sama. Data yang datang dengan urutan lain menggeser nomor dan urutan baris RSC
//! serta urutan `<link rel="preload">`, jadi byte-nya hampir selalu berbeda walau yang dilihat pembaca tetap sama.
use memchr::{memchr, memchr2, memmem};
use ring::digest::{Context, SHA256};
use std::collections::HashMap;

const AWAL: u64 = 0xcbf2_9ce4_8422_2325;
/// Sidik cepat untuk potongan kecil, delapan byte sekali jalan. Yang tampak di halaman tetap memakai SHA-256.
fn cacah(b: &[u8]) -> u64 {
    let (utuh, sisa) = b.as_chunks::<8>();
    let mut akhir = [0; 8];
    akhir[..sisa.len()].copy_from_slice(sisa);
    aduk(utuh.iter().fold(AWAL ^ b.len() as u64, |n, x| aduk(n, u64::from_le_bytes(*x))), u64::from_le_bytes(akhir))
}
/// `n` diputar dulu supaya tidak bisa ditukar dengan `x`: kalau bisa, [1,[2]] dan [2,[1]] jadi sama.
fn aduk(n: u64, x: u64) -> u64 {
    let k = (n.rotate_left(23) ^ x) as u128 * 0x9e37_79b9_7f4a_7c15;
    (k as u64 ^ (k >> 64) as u64).rotate_left(29)
}

/// None kalau ada bentuk yang tidak dikenal. Pemanggilnya lalu memakai sidik byte biasa.
pub fn halaman(html: &[u8]) -> Option<u64> {
    const DORONG: &[u8] = b"self.__next_f.push(";
    let (mut luar, mut jumlah, mut rsc, mut p) = (Context::new(&SHA256), 0u64, Vec::with_capacity(html.len() / 2), 0);
    while let Some(i) = memmem::find(&html[p..], DORONG).map(|i| p + i) {
        let skrip = p + memmem::rfind(&html[p..i], b"<script")?;
        jumlah = jumlah.wrapping_add(tampak(&html[p..skrip], &mut luar));
        p = i + DORONG.len();
        p += 4 + teks_json(html[p..].strip_prefix(b"[1,\"")?, &mut rsc)?;
        p += html[p..].starts_with(b"])</script>").then_some(11)?;
    }
    jumlah = jumlah.wrapping_add(tampak(&html[p..], &mut luar)).wrapping_add(baris(&rsc));
    Some(jumlah.wrapping_add(u64::from_le_bytes(luar.finish().as_ref()[..8].try_into().ok()?)))
}
/// Semua yang di luar potongan RSC dihitung berurutan, kecuali `<link rel="preload">` yang hanya dijumlahkan.
fn tampak(b: &[u8], luar: &mut Context) -> u64 {
    let (mut jumlah, mut p) = (0u64, 0);
    while let Some(i) = memmem::find(&b[p..], b"<link rel=\"preload\"").map(|i| p + i) {
        let Some(z) = memchr(b'>', &b[i..]).map(|n| i + n + 1) else { break };
        luar.update(&b[p..i]);
        jumlah = jumlah.wrapping_add(cacah(&b[i..z]));
        p = z;
    }
    luar.update(&b[p..]);
    jumlah
}

/// Membuka satu teks JSON tanpa kutip pembukanya. Hasilnya banyaknya byte yang dibaca, termasuk kutip penutup.
fn teks_json(b: &[u8], h: &mut Vec<u8>) -> Option<usize> {
    let hex = |i: usize| -> Option<u32> { u32::from_str_radix(std::str::from_utf8(b.get(i..i + 4)?).ok()?, 16).ok() };
    let mut i = 0;
    loop {
        let n = memchr2(b'"', b'\\', &b[i..])?;
        h.extend_from_slice(&b[i..i + n]);
        i += n;
        if b[i] == b'"' { return Some(i + 1); }
        let c = *b.get(i + 1)?;
        i += 2;
        h.push(match c {
            b'n' => b'\n', b'r' => b'\r', b't' => b'\t', b'b' => 8, b'f' => 12, b'"' | b'\\' | b'/' => c,
            b'u' => {
                let mut n = hex(i)?;
                i += 4;
                if (0xd800..0xdc00).contains(&n) {
                    if b.get(i..i + 2)? != b"\\u" { return None; }
                    n = 0x10000 + ((n - 0xd800) << 10) + hex(i + 2)?.checked_sub(0xdc00).filter(|r| *r < 0x400)?;
                    i += 6;
                }
                h.extend_from_slice(char::from_u32(n)?.encode_utf8(&mut [0; 4]).as_bytes());
                continue;
            }
            _ => return None,
        });
    }
}

/// Isi RSC sebagai pohon nilai. Rujukan antarbaris dibaca sebagai nilai yang ditunjuknya, karena nilai yang sama bisa ditulis React langsung di tempatnya,
/// di baris sendiri, atau sebagai rujukan ke tempat lain, tergantung data mana yang datang lebih dulu.
struct Pohon<'a> { b: &'a [u8], isi: Vec<Isi>, sidik: Vec<u64>, anak: Vec<u32>, baris: Vec<(u32, u32)>, kunci: HashMap<(u32, u64), u32> }
/// Pasangan angkanya letak: untuk wadah di `anak`, untuk jalur rujukan di `b`.
#[derive(Clone, Copy)]
enum Isi { Teks, Larik(u32, u32), Objek(u32, u32), Rujuk(u32, (u32, u32)), Ke(u32) }
/// Isi `sidik` selama belum jadi. Rujukan yang berputar ke induknya sendiri ikut memakai nilai SEDANG.
const BELUM: u64 = 0;
const SEDANG: u64 = 1;
/// Batas rujukan yang bersambung ke rujukan lain.
const DALAM: u32 = 200;

fn baris(b: &[u8]) -> u64 {
    let (mut h, mut p) = (Pohon { b, isi: Vec::with_capacity(b.len() / 12), sidik: Vec::with_capacity(b.len() / 12), anak: Vec::with_capacity(b.len() / 12), baris: vec![], kunci: HashMap::new() }, 0);
    while let Some(i) = memchr(b':', &b[p..]).map(|i| p + i + 1) {
        // petunjuk pramuat tidak bernomor
        let nomor = nomor(&b[p..i - 1]).unwrap_or(u32::MAX);
        let n;
        (n, p) = if let Some((a, z)) = teks_mentah(b, i) { (h.tambah(Isi::Teks, aduk(cacah(&b[a..z]), b[i] as u64)), z) } else {
            let z = memchr(b'\n', &b[i..]).map_or(b.len(), |k| i + k);
            (h.baca(i, z), (z + 1).min(b.len()))
        };
        h.baris.push((nomor, n));
    }
    // potongan sebuah aliran bernomor sama dan urutannya tetap
    h.baris.sort_by_key(|x| x.0);
    let semua = std::mem::take(&mut h.baris);
    for k in semua.chunk_by(|a, b| a.0 == b.0 && a.0 != u32::MAX) { let n = h.deret(&k.iter().map(|x| x.1).collect::<Vec<_>>()); h.baris.push((k[0].0, n)); }
    // Yang dijumlahkan hanya baris yang tidak ditunjuk baris lain, karena isi yang ditunjuk sudah terhitung di penunjuknya.
    let mut akar = vec![true; h.baris.len()];
    for x in &h.isi { if let Isi::Rujuk(nomor, (a, z)) = x && a == z && let Some(k) = h.cari(*nomor) { akar[k] = false; } }
    let mut jumlah = 0u64;
    for akar_saja in [true, false] {
        for (k, akar) in akar.iter().enumerate() {
            let n = h.baris[k].1;
            // putaran kedua hanya untuk baris yang saling menunjuk tanpa akar
            if *akar == akar_saja && (akar_saja || h.sidik[n as usize] == BELUM) { jumlah = jumlah.wrapping_add(h.hitung(n)); }
        }
    }
    jumlah
}
impl Pohon<'_> {
    fn tambah(&mut self, isi: Isi, sidik: u64) -> u32 { self.isi.push(isi); self.sidik.push(sidik); self.isi.len() as u32 - 1 }
    fn wadah(&mut self, objek: bool, anak: &[u32]) -> u32 {
        let a = self.anak.len() as u32;
        self.anak.extend_from_slice(anak);
        let z = self.anak.len() as u32;
        self.tambah(if objek { Isi::Objek(a, z) } else { Isi::Larik(a, z) }, BELUM)
    }
    /// Satu nilai diwakili dirinya sendiri, supaya sama dengan nilai yang ditulis langsung di tempatnya.
    fn deret(&mut self, anak: &[u32]) -> u32 { if let [n] = anak { *n } else { self.wadah(false, anak) } }
    /// Membaca isi satu baris. Bentuk yang rusak dibaca seadanya.
    fn baca(&mut self, mut i: usize, z: usize) -> u32 {
        let (b, elemen, mut anak, mut lapis) = (&self.b[..z], cacah(b"\"$\""), vec![], vec![]);
        while let Some(c) = b.get(i) {
            let awal = i;
            let sampai = |f: fn(&u8) -> bool| b[awal..].iter().position(|c| !f(c)).map_or(b.len(), |k| awal + k);
            i = match c {
                b'"' => loop {
                    let Some(n) = b.get(i + 1..).and_then(|x| memchr2(b'"', b'\\', x)) else { break b.len() };
                    i += n + 2;
                    if b[i - 1] == b'"' { break i; }
                },
                b'-' | b'0'..=b'9' => sampai(|c| matches!(c, b'0'..=b'9' | b'+' | b'-' | b'.' | b'E' | b'e')),
                // true, false, null, dan huruf jenis baris
                b'a'..=b'z' | b'A'..=b'Z' => sampai(u8::is_ascii_alphabetic),
                b'[' | b'{' => { lapis.push((*c == b'{', anak.len())); i += 1; continue; }
                b']' | b'}' => { if let Some((objek, n)) = lapis.pop() { let x = self.wadah(objek, &anak[n..]); anak.truncate(n); anak.push(x); } i += 1; continue; }
                _ => { i += 1; continue; }
            };
            let t = &b[awal..i];
            // kunci objek ditulis apa adanya, jadi "$100" di sana bukan rujukan
            let kunci = matches!(lapis.last(), Some((true, n)) if (anak.len() - n) % 2 == 0);
            let n = if !kunci && let Some((nomor, p)) = rujukan(t) { self.tambah(Isi::Rujuk(nomor, ((awal + p) as u32, i as u32 - 1)), BELUM) }
                // halaman dinamis: kunci React acak per permintaan (21 huruf + v atau m), selalu tepat sesudah nama komponennya
                else if acak(t) && let Some((false, n)) = lapis.last() && let [e, k] = anak[*n..] && self.sidik[e as usize] == elemen && matches!(self.isi[k as usize], Isi::Rujuk(..)) { self.tambah(Isi::Teks, AWAL) }
                else { self.tambah(Isi::Teks, cacah(t)) };
            anak.push(n);
        }
        self.deret(&anak)
    }
    fn cari(&self, nomor: u32) -> Option<usize> { self.baris.binary_search_by_key(&nomor, |x| x.0).ok() }
    /// Nilai yang ditunjuk `n`. Setiap rujukan dicari sekali saja; yang tidak ada tujuannya menjadi wadah kosong.
    fn tuju(&mut self, n: u32, dalam: u32) -> u32 {
        if let Isi::Rujuk(nomor, jalur) = self.isi[n as usize] {
            self.isi[n as usize] = Isi::Larik(0, 0);
            if let Some(t) = self.telusur(nomor, jalur, dalam) { self.isi[n as usize] = Isi::Ke(t); }
        }
        match self.isi[n as usize] { Isi::Ke(t) if dalam < DALAM => self.tuju(t, dalam + 1), _ => n }
    }
    /// Jalur seperti `:props:data:0`, yang bisa melewati rujukan lain. Elemen ditulis `["$", type, key, props]`.
    fn telusur(&mut self, nomor: u32, (a, z): (u32, u32), dalam: u32) -> Option<u32> {
        let mut n = self.baris[self.cari(nomor).filter(|_| dalam < DALAM)?].1;
        let b = self.b;
        for ruas in b[a as usize..z as usize].split(|c| *c == b':').skip(1) {
            n = self.tuju(n, dalam + 1);
            n = match self.isi[n as usize] {
                Isi::Objek(a, z) => self.di_objek(a, z, cacah(&[b"\"", ruas, b"\""].concat()))?,
                Isi::Larik(a, z) => *self.anak[a as usize..z as usize].get(match ruas { b"type" => 1, b"key" => 2, b"props" => 3, _ => std::str::from_utf8(ruas).ok()?.parse().ok()? })?,
                _ => return None,
            };
        }
        Some(n)
    }
    /// Isi objek menurut sidik kuncinya. Objek besar dibuatkan daftar sekali saja, karena setiap isinya bisa ditunjuk sendiri-sendiri.
    fn di_objek(&mut self, a: u32, z: u32, kunci: u64) -> Option<u32> {
        let mut isi = self.anak[a as usize..z as usize].chunks_exact(2).map(|x| (self.sidik[x[0] as usize], x[1]));
        if z - a <= 64 { return isi.find(|x| x.0 == kunci).map(|x| x.1); }
        if self.kunci.insert((a, BELUM), 0).is_none() { for (k, n) in isi { self.kunci.entry((a, k)).or_insert(n); } }
        self.kunci.get(&(a, kunci)).copied()
    }
    /// Sidik satu nilai beserta semua yang ditunjuknya. Urutan isinya ikut dihitung. Tanpa rekursi, supaya halaman yang bersarang dalam tidak menghabiskan tumpukan.
    fn hitung(&mut self, akar: u32) -> u64 {
        let mut antre = vec![akar];
        while let Some(&n) = antre.last() {
            let i = n as usize;
            match self.sidik[i] {
                BELUM => {
                    self.sidik[i] = SEDANG;
                    self.tuju(n, 0);
                    match self.isi[i] {
                        Isi::Larik(a, z) | Isi::Objek(a, z) => antre.extend(self.anak[a as usize..z as usize].iter().filter(|x| self.sidik[**x as usize] == BELUM)),
                        Isi::Ke(t) if self.sidik[t as usize] == BELUM => antre.push(t),
                        _ => {}
                    }
                    continue;
                }
                SEDANG => {
                    let lipat = |awal: u64, a: u32, z: u32| self.anak[a as usize..z as usize].iter().fold(awal, |x, n| aduk(x, self.sidik[*n as usize].max(SEDANG + 1)));
                    let x = match self.isi[i] { Isi::Larik(a, z) => lipat(AWAL, a, z), Isi::Objek(a, z) => lipat(!AWAL, a, z), Isi::Ke(t) => self.sidik[t as usize], _ => AWAL };
                    self.sidik[i] = x.max(SEDANG + 1);
                }
                _ => {}
            }
            antre.pop();
        }
        self.sidik[akar as usize]
    }
}
fn nomor(t: &[u8]) -> Option<u32> { u32::from_str_radix(std::str::from_utf8(t).ok().filter(|t| !t.starts_with('+'))?, 16).ok() }
/// "$1f", "$L1f", "$@1f", atau "$1f:props:data": nomor baris yang ditunjuk dan letak jalurnya. Teks biasa yang berawalan $ ditulis "$$".
fn rujukan(t: &[u8]) -> Option<(u32, usize)> {
    let r = t.strip_prefix(b"\"$")?.strip_suffix(b"\"")?;
    let n = usize::from(matches!(r.first()?, b'L' | b'@' | b'Q' | b'W' | b'B' | b'K' | b'F' | b'h' | b'Z' | b'i'));
    let z = memchr(b':', r).unwrap_or(r.len());
    // nomor ditulis dengan huruf kecil, jadi tidak tertukar dengan tanggal ("$D2026-...")
    let angka = r.get(n..z).filter(|x| !x.iter().any(u8::is_ascii_uppercase))?;
    Some((nomor(angka)?, 2 + z))
}
fn acak(t: &[u8]) -> bool { t.len() == 24 && matches!(t[22], b'v' | b'm') && t[1..22].iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')) }
/// Letak isi baris yang ditulis mentah: `T<panjang hex>,<teks>`, atau huruf lain untuk Blob dan larik angka. Tidak diakhiri baris baru.
fn teks_mentah(b: &[u8], i: usize) -> Option<(usize, usize)> {
    if !b"TAOobUSsLlGgMmV".contains(b.get(i)?) { return None; }
    let k = i + b[i..].iter().take(10).position(|c| *c == b',')?;
    let z = (k + 1).checked_add(nomor(&b[i + 1..k])? as usize)?;
    (z <= b.len()).then_some((k + 1, z))
}

#[cfg(test)]
mod uji {
    use super::*;
    fn json(t: &str) -> Option<String> { let mut h = vec![]; teks_json(t.as_bytes(), &mut h).filter(|n| *n == t.len()).map(|_| String::from_utf8(h).unwrap()) }
    #[test]
    fn teks_dibuka() {
        assert_eq!(json(r#"1:\"a\u003cb\\n\"\n é \ud83d\ude00\t""#).unwrap(), "1:\"a<b\\n\"\n é 😀\t");
        for rusak in ["abc", r#"\ud83d""#, r#"\ud83d\u0041""#, r#"\u12""#, r#"\q""#, r#"a\"#, ""] { assert_eq!(json(rusak), None, "{rusak}"); }
    }
    #[test]
    fn urutan_data_tidak_berpengaruh() {
        let s = |r: &str| baris(r.as_bytes());
        let a = "1:[\"$\",\"p\",null,{\"children\":[5,\" kali\",\"$L2\"]}]\n2:T3,\"a\n3:\"x\\\"y\"\n";
        assert_eq!(s(a), s("9:\"x\\\"y\"\nb:T3,\"a\n1:[\"$\",\"p\",null,{\"children\":[5,\" kali\",\"$Lb\"]}]\n"), "nomor dan urutan baris");
        for (dari, jadi) in [("5", "6"), ("kali", "kale"), ("T3,\"a\n", "T3,\"b\n"), ("null", "true"), ("x\\\"y", "x\\\"z")] { assert_ne!(s(a), s(&a.replace(dari, jadi)), "{dari} jadi {jadi}"); }
        let k = |k: &str| s(&format!("1:[\"$\",\"$Le\",\"{k}\",{{\"children\":\"{k}\"}}]"));
        assert_eq!(s("1:[\"$\",\"$Le\",\"E2XtfKrVfSg0Gy3Yjkxn8v\",{}]"), s("1:[\"$\",\"$L1f\",\"0123456789abcdefghi-_v\",{}]"), "kunci acak halaman dinamis");
        assert_ne!(k("E2XtfKrVfSg0Gy3Yjkxn8v"), k("0123456789abcdefghi-_v"), "teks yang sama di tempat lain tetap dihitung");
        assert_ne!(k("berita-terbaru"), k("berita-terpopuler"));
        let suara = |a: u32, b: u32| s(&format!("1:[\"$\",\"$L2\",null,{{\"data\":[{{\"nama\":\"Andi\",\"suara\":{a}}},{{\"nama\":\"Budi\",\"suara\":{b}}}]}}]"));
        assert_ne!(suara(120, 95), suara(95, 120), "nilai yang tertukar");
        assert_ne!(s("1:[3,1,2]"), s("1:[1,2,3]"), "urutan di dalam larik");
        let tim = |a: &str, b: &str| s(&format!("1:[\"$\",\"$L2\",null,{{\"baris\":[{{\"tim\":\"{a}\"}},{{\"tim\":\"{b}\"}}]}}]"));
        assert_ne!(tim("Lampung", "Metro"), tim("Metro", "Lampung"), "urutan objek yang baru digambar di browser");
        for (a, b) in [("[1,[2]]", "[2,[1]]"), ("[1,[1]]", "[2,[2]]"), ("[[],{}]", "[{},[]]"), ("[[1],{\"a\":[1]}]", "[{\"a\":[1]},[1]]"), ("{\"$100\":1}", "{\"$250\":1}"), ("{\"$1\":1,\"$2\":1}", "{\"$2\":1,\"$1\":1}")] { assert_ne!(s(&format!("0:{a}")), s(&format!("0:{b}")), "{a}"); }
        for jenis in ["T", "A", "s", "V"] { assert_ne!(s(&format!("1:{jenis}4,x\0_\x000:\"$1\"\n")), s(&format!("1:{jenis}4,_\0x\x000:\"$1\"\n")), "isi mentah {jenis}"); }
        assert_eq!(s("1:o3,a\nb0:[\"$1\",2]\n"), s("0:[\"$a\",2]\na:o3,a\nb"));
        assert_eq!(s("1:[\"$\",\"b\",null,{\"children\":[[\"$\",\"i\",\"1\",{}],[\"$\",\"i\",\"2\",{}]]}]"), s("1:[\"$\",\"b\",null,{\"children\":\"$L4\"}]\n4:[\"$L5\",[\"$\",\"i\",\"2\",{}]]\n5:[\"$\",\"i\",\"1\",{}]\n"), "deretan elemen di tempatnya atau di baris sendiri");
        assert_eq!(s("1:[\"$\",\"b\",null,{\"children\":[\"$\",\"i\",null,{\"id\":7}]}]"), s("1:[\"$\",\"b\",null,{\"children\":\"$L4\"}]\n4:[\"$\",\"i\",null,{\"id\":7}]\n"), "elemen di tempatnya atau di baris sendiri");
        for rusak in ["1:]", "1:}}[", "1", "1:T", "1:Tzz,a", "1:Tff,a", "1:\"a", "1:\"\\", "1:\"$", ":", "1:-", "1:Tffffffffffffffff,a", "1:{\"a\"}\n2:\"$1:a:b\"", "1:\"$1\"", "1:\"$2:a\"\n2:\"$1:b\"", "1:[\"$1:0:0\"]", "1:\"$ffffffff\""] { s(rusak); }
    }
    #[test]
    fn rujukan_dibaca_sebagai_isinya() {
        let s = |r: &str| baris(r.as_bytes());
        // dua komponen memakai menu yang sama: yang selesai lebih dulu menuliskan isinya, yang lain hanya menunjuknya
        let menu = "[{\"id\":1},{\"id\":2}]";
        let atas_dulu = format!("0:[\"$L2\",\"$L3\"]\n2:[\"$\",\"nav\",null,{{\"menu\":{menu},\"judul\":\"atas\"}}]\n3:[\"$\",\"footer\",null,{{\"menu\":\"$2:props:menu\",\"hak\":\"cipta\"}}]\n");
        let bawah_dulu = format!("0:[\"$L2\",\"$L3\"]\n3:[\"$\",\"footer\",null,{{\"menu\":{menu},\"hak\":\"cipta\"}}]\n2:[\"$\",\"nav\",null,{{\"menu\":\"$3:props:menu\",\"judul\":\"atas\"}}]\n");
        assert_eq!(s(&atas_dulu), s(&bawah_dulu), "data bersama ditulis di tempat lain");
        assert_ne!(s(&atas_dulu), s(&atas_dulu.replace("\"$2:props:menu\"", "\"$2:props:menu:0\"")));
        assert_eq!(s(&atas_dulu.replace("\"$2:props:menu\"", "\"$2:props:menu:1\"")), s(&atas_dulu.replace("\"$2:props:menu\"", "{\"id\":2}")), "jalur sampai ke isi larik");
        let harga = |k: &str| s(&format!("0:{{\"daftar\":{{\"$100\":{{\"id\":1}},\"$200\":{{\"id\":2}}}},\"pilih\":\"$0:daftar:{k}\"}}"));
        assert!(harga("$100") != harga("$200") && harga("$200") == s("0:{\"daftar\":{\"$100\":{\"id\":1},\"$200\":\"$1\"},\"pilih\":\"$1\"}\n1:{\"id\":2}"), "kunci berawalan $");
        let besar = |n: u32| { let isi: String = (0..100).map(|k| format!("\"b{k}\":{{\"id\":{k}}},")).collect(); s(&format!("0:{{\"menurut\":{{{isi}\"akhir\":0}},\"pilih\":\"$0:menurut:b{n}\"}}")) };
        assert!(besar(98) != besar(99) && besar(99) != besar(100), "kunci objek besar");
        // induk dan anak yang saling menunjuk, ditulis dari dua arah
        assert_eq!(s("0:[\"$L1\",\"$L2\"]\n1:{\"p\":{\"nama\":\"induk\",\"anak\":{\"nama\":\"anak\",\"induk\":\"$1:p\"}}}\n2:{\"x\":\"$1:p:anak\"}\n"), s("0:[\"$L1\",\"$L2\"]\n2:{\"x\":{\"nama\":\"anak\",\"induk\":{\"nama\":\"induk\",\"anak\":\"$2:x\"}}}\n1:{\"p\":\"$2:x:induk\"}\n"), "data berlingkar");
        // yang berubah hanya apa yang ditunjuk
        let populer = |a: u8, b: u8| s(&format!("0:[{{\"baru\":[{{\"id\":1}},{{\"id\":2}}]}},{{\"populer\":[\"$0:0:baru:{a}\",\"$0:0:baru:{b}\"]}}]"));
        assert_ne!(populer(0, 1), populer(1, 0), "urutan data bersama");
        let teks = |a: u8, b: u8| s(&format!("0:{{\"a\":\"$1\",\"b\":\"$2\"}}\n{a}:T4,satu{b}:T3,dua"));
        assert!(teks(1, 2) != teks(2, 1), "teks panjang yang tertukar");
        let janji = |a: u32, b: u32| s(&format!("0:{{\"a\":\"$@1\",\"b\":\"$@2\"}}\n1:{a}\n2:{b}\n"));
        assert_ne!(janji(120, 95), janji(95, 120), "janji yang tertukar");
        assert_eq!(janji(120, 95), s("0:{\"a\":\"$@a\",\"b\":\"$@b\"}\nb:95\na:120\n"));
        let tab = |a: &str, b: &str| s(&format!("0:[\"$\",\"$L1\",null,{{\"panel\":[[\"$\",\"li\",\"{a}\",{{}}],[\"$\",\"li\",\"{b}\",{{}}]]}}]\n1:I[5,[],\"Tab\"]\n"));
        assert_ne!(tab("a", "b"), tab("b", "a"), "urutan elemen yang belum terlihat");
        // yang bukan rujukan dibaca apa adanya
        for (a, b) in [("$$1", "$$2"), ("$D2026-01-01T00:00:00.000Z", "$D2026-01-02T00:00:00.000Z"), ("$n12", "$n13"), ("$undefined", "$NaN"), ("$Sreact.fragment", "$Sreact.suspense")] { assert_ne!(s(&format!("0:[\"{a}\"]")), s(&format!("0:[\"{b}\"]")), "{a}"); }
        // aliran: beberapa potongan dengan nomor yang sama
        assert_ne!(s("0:\"$1\"\n1:X\n1:5\n1:6\n1:C\n"), s("0:\"$1\"\n1:X\n1:6\n1:5\n1:C\n"));
        assert_eq!(s("0:\"$1\"\n1:X\n1:5\n1:C\n"), s("1:X\n0:\"$1\"\n1:5\n1:C\n"));
        // baris yang tidak ditunjuk siapa pun, juga yang saling menunjuk, tetap dihitung
        assert_ne!(s("0:1\n5:{\"a\":\"$6\"}\n6:{\"b\":\"$5\",\"c\":1}\n"), s("0:1\n5:{\"a\":\"$6\"}\n6:{\"b\":\"$5\",\"c\":2}\n"));
        assert_ne!(s("0:1\n:HL[\"a.css\",\"style\"]\n"), s("0:1\n:HL[\"b.css\",\"style\"]\n"));
        assert_eq!(s(":HL[1]\n:HL[2]\n0:1\n"), s("0:1\n:HL[2]\n:HL[1]\n"));
    }
    #[test]
    fn halaman_besar_tetap_ringan() {
        // bersarang dalam, rujukan berantai, dan ribuan rujukan ke satu larik atau satu objek
        let dalam = format!("0:{}{}", "[".repeat(200_000), "]".repeat(200_000));
        let rantai: String = (0..50_000).map(|n| format!("{n:x}:[\"$L{:x}\"]\n", n + 1)).collect();
        let sambung: String = (0..50_000).map(|n| format!("{n:x}:\"$L{:x}\"\n", n + 1)).collect();
        let isi: String = (0..20_000).map(|n| format!("{{\"id\":{n}}},")).collect();
        let kembar: String = (0..20_000).rev().map(|n| format!("\"$1:{n}\",")).collect();
        let kamus = [false, true].map(|r| (0..60_000).map(|n| if r { format!("\"$1:b{n}\",") } else { format!("\"b{n}\":{{\"id\":{n}}},") }).collect::<String>());
        for r in [dalam, rantai, sambung, format!("0:[{kembar}0]\n1:[{isi}0]\n"), format!("0:[{}0]\n1:{{{}\"z\":0}}\n", kamus[1], kamus[0])] {
            let mulai = std::time::Instant::now();
            baris(r.as_bytes());
            assert!(mulai.elapsed().as_secs() < 3, "{} byte butuh {:?}", r.len(), mulai.elapsed());
        }
    }
    #[test]
    fn halaman_utuh() {
        let p = |t: &str| format!("<script>self.__next_f.push([1,{t:?}])</script>");
        let html = |pramuat: [&str; 2], badan: &str, potongan: &[&str], ujung: &str| halaman(format!("<head><link rel=\"preload\" href=\"{}\"/><link rel=\"preload\" href=\"{}\"/></head>{badan}<script>(self.__next_f=self.__next_f||[]).push([0])</script>{}{ujung}", pramuat[0], pramuat[1], potongan.iter().map(|t| p(t)).collect::<String>()).as_bytes());
        let a = html(["a", "b"], "<p>1 2</p>", &["1:\"x\"\n2:\"y\"\n"], "</body>");
        assert!(a.is_some());
        assert_eq!(a, html(["b", "a"], "<p>1 2</p>", &["1:\"y\"\n2:", "\"x\"\n"], "</body>"), "urutan pramuat, urutan baris, dan potongannya");
        for lain in [html(["a", "c"], "<p>1 2</p>", &["1:\"x\"\n2:\"y\"\n"], "</body>"), html(["a", "b"], "<p>2 1</p>", &["1:\"x\"\n2:\"y\"\n"], "</body>"), html(["a", "b"], "<p>1 2</p>", &["1:\"x\"\n2:\"z\"\n"], "</body>"), html(["a", "b"], "<p>1 2</p>", &["1:\"x\"\n2:\"y\"\n"], "<i>susulan</i></body>")] { assert_ne!(a, lain); }
        for aneh in ["<script>self.__next_f.push([3,\"AAAA\"])</script>", "self.__next_f.push([1,\"a\"])</script>", "<script>self.__next_f.push([1,\"a", "<script>self.__next_f.push([1,\"a\"]);lain()</script>"] { assert_eq!(halaman(aneh.as_bytes()), None, "{aneh}"); }
        assert!(halaman(b"").is_some() && halaman(b"<p>bukan Next</p>") != halaman(b"<p>bukan Next.</p>"));
    }
}
