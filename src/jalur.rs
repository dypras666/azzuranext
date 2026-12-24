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
    fn kueri() {
        assert_eq!(pisah_rsc(Some("page=2&_rsc=abc")), (Some("page=2".into()), Some("abc")));
        assert_eq!(pisah_rsc(Some("_rsc=abc")), (None, Some("abc")));
        assert_eq!(pisah_rsc(None), (None, None));
        assert_eq!(kueri_urut("w=640&url=%2Fa&q=75"), kueri_urut("q=75&url=%2Fa&w=640"));
        assert!(punya_kueri(Some("a=1&p%61ge=2"), "page"));
        assert!(!punya_kueri(Some("halaman=2"), "page") && !punya_kueri(None, "page"));
    }
}
