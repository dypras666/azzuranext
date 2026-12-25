//! Pengolahan jalur alamat, termasuk redirect garis miring yang ditiru dari Next.js.

/// Membuka %XX. None kalau rusak atau hasilnya bukan UTF-8.
pub fn buka_persen(s: &str) -> Option<String> {
    if !s.contains('%') { return Some(s.to_owned()); }
    let b = s.as_bytes();
    let (mut h, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        if b[i] == b'%' {
            let hex = |c: u8| (c as char).to_digit(16);
            h.push((hex(*b.get(i + 1)?)? * 16 + hex(*b.get(i + 2)?)?) as u8);
            i += 3;
        } else { h.push(b[i]); i += 1; }
    }
    String::from_utf8(h).ok()
}

/// Ada ruas `.` atau `..`, juga yang disamarkan dengan %2e, %2f, atau garis miring terbalik.
pub fn naik(s: &str) -> bool {
    if !s.contains('.') && !s.contains('%') { return false; }
    let s = s.to_ascii_lowercase().replace("%2e", ".").replace("%2f", "/").replace("%5c", "/").replace('\\', "/");
    s.split('/').any(|r| r == "." || r == "..")
}

fn sederhana(s: &str, tambahan: &[u8]) -> bool { s.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.~".contains(&c) || tambahan.contains(&c)) }

/// Next menulis ulang kueri saat redirect. Hanya bentuk `a=b&c=d` biasa yang pasti tidak berubah.
fn kueri_biasa(k: &str) -> bool { k.split('&').all(|p| p.split_once('=').is_some_and(|(a, b)| !a.is_empty() && sederhana(a, b"") && sederhana(b, b""))) }

/// Dua redirect bawaan untuk `trailingSlash: true`. None berarti tidak perlu, atau tidak yakin sehingga Node yang menjawab.
pub fn garis_miring(jalur: &str, kueri: Option<&str>) -> Option<String> {
    let isi = jalur.strip_prefix('/')?;
    if isi.is_empty() || isi.starts_with(".well-known") || jalur.contains("//") || !sederhana(isi, b"/") || !kueri.is_none_or(kueri_biasa) { return None; }
    let tujuan = match isi.strip_suffix('/') {
        Some(tanpa) => {
            let (depan, akhiran) = tanpa.rsplit('/').next()?.rsplit_once('.')?;
            if depan.is_empty() || akhiran.is_empty() || !akhiran.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') { return None; }
            format!("/{tanpa}")
        }
        None => { if isi.rsplit('/').next()?.contains('.') { return None; } format!("/{isi}/") }
    };
    Some(match kueri { Some(k) => format!("{tujuan}?{k}"), None => tujuan })
}

/// Memisahkan `_rsc` dari kueri: (kueri tanpa `_rsc`, nilai `_rsc`).
pub fn pisah_rsc(kueri: Option<&str>) -> (Option<String>, Option<&str>) {
    let Some(k) = kueri else { return (None, None) };
    let mut rsc = None;
    let sisa: Vec<&str> = k.split('&').filter(|p| match p.strip_prefix("_rsc=") { Some(v) => { rsc = Some(v); false } None => !p.is_empty() }).collect();
    ((!sisa.is_empty()).then(|| sisa.join("&")), rsc)
}

/// Urutan kueri gambar tidak berpengaruh, jadi diurutkan supaya satu gambar hanya tersimpan sekali.
pub fn kueri_urut(k: &str) -> String { let mut p: Vec<&str> = k.split('&').filter(|x| !x.is_empty()).collect(); p.sort_unstable(); p.join("&") }

pub fn punya_kueri(kueri: Option<&str>, nama: &str) -> bool {
    kueri.unwrap_or("").split('&').any(|p| { let k = p.split('=').next().unwrap_or(""); k == nama || buka_persen(k).is_some_and(|b| b == nama) })
}

/// Umur isi (detik) menurut tanggal di alamatnya, seperti `/2019/08/24/judul/`. Dihitung dari akhir hari itu di zona waktu mana pun.
/// None kalau alamatnya tidak bertanggal atau harinya belum lewat.
pub fn umur_tanggal(jalur: &str, kini: u32) -> Option<u32> {
    let mut r = jalur.strip_prefix('/')?.split('/');
    let mut angka = |n: usize| r.next().filter(|x| x.len() == n && x.bytes().all(|c| c.is_ascii_digit())).and_then(|x| x.parse::<i64>().ok());
    let (t, b, h) = (angka(4)?, angka(2)?, angka(2)?);
    if t < 1970 || !(1..=12).contains(&b) || !(1..=31).contains(&h) { return None; }
    // hari sejak 1970, dengan tahun yang dimulai bulan Maret supaya hari kabisat jatuh di ujung
    let (y, m) = if b > 2 { (t, b - 3) } else { (t - 1, b + 9) };
    let hari = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + h - 1 - 719468;
    u32::try_from(kini as i64 - (hari + 1) * 86400 - 43200).ok()
}

#[cfg(test)]
mod uji {
    use super::*;
    #[test]
    fn persen() {
        assert_eq!(buka_persen("/a%20b").as_deref(), Some("/a b"));
        assert_eq!(buka_persen("/%5Bslug%5D").as_deref(), Some("/[slug]"));
        for x in ["/%", "/%2", "/%zz", "/%ff"] { assert_eq!(buka_persen(x), None, "{x}"); }
    }
    #[test]
    fn ruas_naik() {
        for x in ["/../a", "..", "a/..", "a/./b", "/%2e%2E/a", "a%2F..%2fb", "a\\..\\b", "a%5c%2e.%5Cb", "."] { assert!(naik(x), "{x}"); }
        for x in ["", "a/b.jpg", "a..b/c", ".../a", "a/.env", "%2e%2ea", "2020/08/foto%20a.jpg"] { assert!(!naik(x), "{x}"); }
    }
    #[test]
    fn redirect_garis_miring() {
        let g = |j, k| garis_miring(j, k);
        assert_eq!(g("/berita", None).as_deref(), Some("/berita/"));
        assert_eq!(g("/2021/05/02/smsi-lamteng", Some("page=2")).as_deref(), Some("/2021/05/02/smsi-lamteng/?page=2"));
        assert_eq!(g("/robots.txt/", None).as_deref(), Some("/robots.txt"));
        assert_eq!(g("/a/b.c_1/", None).as_deref(), Some("/a/b.c_1"));
        for (j, k) in [("/", None), ("/berita/", None), ("/logo.png", None), ("//jahat.id", None), ("/a//b", None), ("/.well-known/x", None), ("/.well-known", None), ("/a%20b", None), ("/a\\b", None), ("/berita", Some("a")), ("/berita", Some("q=a+b")), ("/.env/", None), ("/a./", None), ("/a.b-c/", None)] {
            assert_eq!(g(j, k), None, "{j} {k:?}");
        }
    }
    #[test]
    fn tanggal_di_alamat() {
        // 24 Agustus 2019 berakhir di semua zona waktu pada 25 Agustus 12.00 UTC
        const AKHIR: u32 = 1566734400;
        assert_eq!(umur_tanggal("/2019/08/24/judul/", AKHIR + 7), Some(7));
        assert_eq!(umur_tanggal("/2019/08/24/judul/", AKHIR - 1), None, "harinya belum lewat");
        assert_eq!(umur_tanggal("/2024/02/29/a/", 1709294400), Some(0));
        for j in ["/", "/berita/", "/2019/8/24/a/", "/2019/13/01/a/", "/2019/08/", "/20190/08/24/", "/a/2019/08/24/", "/2019/08/xx/"] { assert_eq!(umur_tanggal(j, u32::MAX), None, "{j}"); }
    }
    #[test]
    fn kueri() {
        assert_eq!(pisah_rsc(Some("page=2&_rsc=abc")), (Some("page=2".into()), Some("abc")));
        assert_eq!(pisah_rsc(Some("_rsc=abc")), (None, Some("abc")));
        assert_eq!(pisah_rsc(None), (None, None));
        assert_eq!(kueri_urut("w=640&url=%2Fa&q=75"), kueri_urut("q=75&url=%2Fa&w=640"));
        assert!(punya_kueri(Some("a=1&p%61ge=2"), "page"));
        assert!(!punya_kueri(Some("halaman=2"), "page") && !punya_kueri(None, "page"));
    }
}
