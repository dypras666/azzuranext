//! Mencocokkan jalur dengan rute aplikasi, supaya halaman ISR sudah dikenali sebelum Node ditanya.
use crate::jalur::buka_persen;

#[derive(Debug, PartialEq)]
enum Ruas { Tetap(String), Satu, Banyak, BolehKosong }
#[derive(Debug, PartialEq)]
pub struct Rute { ruas: Vec<Ruas>, isr: bool }

impl Rute {
    /// None untuk bentuk yang tidak dikenal, misalnya rute penyadap `(.)foto`.
    pub fn baca(pola: &str, isr: bool) -> Option<Rute> {
        let ruas = pola.split('/').filter(|r| !r.is_empty()).map(|r| match r.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            Some(r) if r.starts_with("[...") => Some(Ruas::BolehKosong),
            Some(r) if r.starts_with("...") => Some(Ruas::Banyak),
            Some(_) => Some(Ruas::Satu),
            None => (!r.contains(['(', '[', '@'])).then(|| Ruas::Tetap(r.to_owned())),
        }).collect::<Option<Vec<_>>>()?;
        Some(Rute { ruas, isr })
    }
    /// Peringkat tiap ruas kalau cocok. Makin kecil makin didahulukan, sama dengan urutan Next: ruas tetap, `[x]`, `[...x]`, lalu `[[...x]]`.
    fn cocok(&self, jalur: &[String]) -> Option<Vec<u8>> {
        let mut nilai = Vec::with_capacity(self.ruas.len());
        for (i, r) in self.ruas.iter().enumerate() {
            nilai.push(match r {
                Ruas::Tetap(t) => { if jalur.get(i)? != t { return None; } 0 }
                Ruas::Satu => { jalur.get(i)?; 1 }
                Ruas::Banyak => { jalur.get(i)?; nilai.push(2); return Some(nilai); }
                Ruas::BolehKosong => { nilai.push(3); return Some(nilai); }
            });
        }
        (jalur.len() == self.ruas.len()).then_some(nilai)
    }
}

/// Nomor rute kalau jalur ini halaman ISR. None juga berarti ragu, dan yang ragu diperlakukan seperti halaman biasa.
pub fn isr(rute: &[Rute], jalur: &str) -> Option<usize> {
    let j = jalur.strip_prefix('/')?;
    let j = j.strip_suffix('/').unwrap_or(j);
    let ruas: Vec<String> = if j.is_empty() { vec![] } else { j.split('/').map(|r| buka_persen(r).filter(|r| !r.is_empty() && !r.contains(['/', '\\']))).collect::<Option<_>>()? };
    rute.iter().enumerate().filter_map(|(i, r)| Some((r.cocok(&ruas)?, i))).min().map(|x| x.1).filter(|i| rute[*i].isr)
}

#[cfg(test)]
mod uji {
    use super::*;
    #[test]
    fn urutan_rute() {
        let r: Vec<_> = [("/[a]/[b]/[c]/[slug]", true), ("/wp-content/uploads/[...path]", false), ("/", true), ("/berita", false), ("/berita/[slug]", false), ("/tetap", true), ("/dok/[[...x]]", true), ("/a/[b]/c/d", false)].iter().map(|(p, i)| Rute::baca(p, *i).unwrap()).collect();
        let k = |j| isr(&r, j);
        assert_eq!((k("/2019/08/24/judul/"), k("/2019/08/24/judul"), k("/"), k("/tetap/")), (Some(0), Some(0), Some(2), Some(5)));
        assert_eq!((k("/dok/"), k("/dok/a/b/")), (Some(6), Some(6)));
        for j in ["/berita/", "/berita/x/", "/wp-content/uploads/2020/a.jpg", "/a/b/c/d/", "/2019/08/24/", "/2019/08/24/judul/lagi/", "/2019//24/judul/", "/2019/08/24/ju%2Fdul/", "/2019/08/24/%zz/", "tanpa"] { assert_eq!(k(j), None, "{j}"); }
        assert_eq!(k("/2019/08/24/%E2%80%9Cjudul/"), Some(0));
        assert_eq!(Rute::baca("/foto/(.)[id]", true), None);
    }
}
