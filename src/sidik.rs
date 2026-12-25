//! Sidik isi halaman Next yang tidak berubah kalau isinya sama. Data yang datang dengan urutan lain menggeser nomor dan urutan baris RSC
//! serta urutan `<link rel="preload">`, jadi byte-nya hampir selalu berbeda walau yang dilihat pembaca tetap sama.
use memchr::{memchr, memchr2, memmem};
use ring::digest::{Context, SHA256};

const FNV: u64 = 0xcbf2_9ce4_8422_2325;
fn fnv(b: &[u8]) -> u64 { b.iter().fold(FNV, |n, c| (n ^ *c as u64).wrapping_mul(0x100_0000_01b3)) }

/// None kalau ada bentuk yang tidak dikenal. Pemanggilnya lalu memakai sidik byte biasa.
pub fn halaman(html: &[u8]) -> Option<u64> {
    const AWAL: &[u8] = b"self.__next_f.push(";
    let (mut luar, mut jumlah, mut rsc, mut p) = (Context::new(&SHA256), 0u64, Vec::with_capacity(html.len() / 2), 0);
    while let Some(i) = memmem::find(&html[p..], AWAL).map(|i| p + i) {
        let skrip = p + memmem::rfind(&html[p..i], b"<script")?;
        jumlah = jumlah.wrapping_add(tampak(&html[p..skrip], &mut luar));
        p = i + AWAL.len();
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
        jumlah = jumlah.wrapping_add(fnv(&b[i..z]));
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

/// Jumlah sidik semua elemen dan baris teks mentah di RSC, tanpa rujukan antarbaris.
fn baris(b: &[u8]) -> u64 {
    let (mut n, mut p) = (0u64, 0);
    while let Some(i) = memchr(b':', &b[p..]).map(|i| p + i + 1) {
        // baris teks mentah: id:T<panjang hex>,<teks>
        if b.get(i) == Some(&b'T') && let Some((a, z)) = teks_mentah(b, i + 1) { n = n.wrapping_add(fnv(&b[a..z])); p = z; continue; }
        let z = memchr(b'\n', &b[i..]).map_or(b.len(), |k| i + k);
        n = n.wrapping_add(satu_baris(&b[i..z]));
        p = (z + 1).min(b.len());
    }
    n
}
/// Isi larik dan objek dihitung berurutan dan ikut induknya, supaya nilai atau data yang tertukar ketahuan. Elemen (`["$",...`) cukup dijumlahkan,
/// karena React kadang menulisnya langsung di tempatnya dan kadang di baris tersendiri. Urutannya sudah terlihat di HTML.
fn satu_baris(b: &[u8]) -> u64 {
    let (mut n, mut i, mut rujukan, mut lapis) = (0u64, 0, 0, vec![(FNV, false)]);
    let campur = |x: &mut u64, y: u64| *x = (*x ^ y).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29);
    while let Some(c) = b.get(i) {
        let awal = i;
        let sampai = |f: fn(&u8) -> bool| b[awal..].iter().position(|c| !f(c)).map_or(b.len(), |k| awal + k);
        i = match c {
            b'"' => {
                i += 1;
                while b.get(i).is_some_and(|c| *c != b'"') { i += if b[i] == b'\\' { 2 } else { 1 }; }
                (i + 1).min(b.len())
            }
            b'-' | b'0'..=b'9' => sampai(|c| matches!(c, b'0'..=b'9' | b'+' | b'-' | b'.' | b'E' | b'e')),
            b'a'..=b'z' => sampai(u8::is_ascii_lowercase),
            b'[' | b'{' => { lapis.push((FNV, b[i + 1..].starts_with(b"\"$\","))); i += 1; continue; }
            b']' | b'}' if lapis.len() > 1 => {
                let (x, elemen) = lapis.pop().unwrap_or_default();
                // yang hanya berisi elemen atau rujukan tidak dihitung, karena bentuk itu bergantung pada urutan datangnya data
                if elemen { n = n.wrapping_add(x); } else if x != FNV && let Some((y, _)) = lapis.last_mut() { campur(y, x); }
                i += 1;
                continue;
            }
            _ => { i += 1; continue; }
        };
        // "$..." menunjuk baris lain, kecuali teks berawalan $ ("$$"), tanggal ("$D"), dan bilangan besar ("$n")
        if *c == b'"' && b.get(awal + 1) == Some(&b'$') && !matches!(b.get(awal + 2), Some(b'$' | b'D' | b'n')) { rujukan = i; continue; }
        // halaman dinamis: kunci React acak per permintaan (21 huruf + v atau m), selalu tepat sesudah nama komponennya
        if rujukan > 0 && awal == rujukan + 1 && acak(&b[awal..i]) { continue; }
        if let Some((x, _)) = lapis.last_mut() { campur(x, fnv(&b[awal..i])); }
    }
    lapis.iter().filter(|x| x.0 != FNV).fold(n, |n, x| n.wrapping_add(x.0))
}
fn acak(t: &[u8]) -> bool { t.len() == 24 && matches!(t[22], b'v' | b'm') && t[1..22].iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')) }
fn teks_mentah(b: &[u8], i: usize) -> Option<(usize, usize)> {
    let k = i + b[i..].iter().take(9).position(|c| *c == b',')?;
    let z = (k + 1).checked_add(usize::from_str_radix(std::str::from_utf8(&b[i..k]).ok()?, 16).ok()?)?;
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
        assert_eq!(s(a), s("9:\"x\\\"y\"\nb:T3,\"a\n1:[\"$\",\"p\",null,{\"children\":[5,\" kali\",\"$L9\"]}]\n"), "nomor dan urutan baris");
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
        assert_eq!(s("1:[\"$\",\"b\",null,{\"children\":[[\"$\",\"i\",\"1\",{}],[\"$\",\"i\",\"2\",{}]]}]"), s("1:[\"$\",\"b\",null,{\"children\":\"$L4\"}]\n4:[\"$L5\",[\"$\",\"i\",\"2\",{}]]\n5:[\"$\",\"i\",\"1\",{}]\n"), "deretan elemen di tempatnya atau di baris sendiri");
        assert_eq!(s("1:[\"$\",\"b\",null,{\"children\":[\"$\",\"i\",null,{\"id\":7}]}]"), s("1:[\"$\",\"b\",null,{\"children\":\"$L4\"}]\n4:[\"$\",\"i\",null,{\"id\":7}]\n"), "elemen di tempatnya atau di baris sendiri");
        for rusak in ["1:]", "1:}}[", "1", "1:T", "1:Tzz,a", "1:Tff,a", "1:\"a", "1:\"\\", "1:\"$", ":", "1:-", "1:Tffffffffffffffff,a"] { s(rusak); }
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
