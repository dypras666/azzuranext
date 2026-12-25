//! Memantau satu alamat di server data. Selama isinya tetap, halaman yang lewat umurnya dianggap masih berlaku, jadi Node tidak perlu menyusunnya lagi.
//! Diperiksa hanya kalau ada halaman basi yang diminta, paling sering sekali semenit.
use crate::{atur::Pantauan, badan::{Badan, kumpul_semua}, kunci, padat, simpan::kini, terus::Terus};
use hyper::{HeaderMap, Request, StatusCode, header::{self, HeaderValue}};
use serde_json::Value;
use std::{cell::{Cell, RefCell}, fs, path::PathBuf, rc::Rc, time::Duration};
use tokio::{sync::Notify, task::spawn_local, time::timeout};

const TIAP: u32 = 60;
/// Halaman yang disusun segera setelah perubahan bisa masih memakai data lama dari simpanan aplikasi (lazimnya paling lama 5 menit), jadi belum dipercaya.
const JEDA: u32 = 330;

pub struct Pantau { a: Pantauan, terus: Terus, catatan: PathBuf, sidik: Cell<u128>, berubah: Cell<u32>, dicek: Cell<u32>, sehat: Cell<bool>, sedang: RefCell<Option<Rc<Notify>>> }

impl Pantau {
    /// Sidik terakhir dibaca dari disk, supaya pelayan yang baru dinyalakan ulang tidak menganggap semuanya berubah.
    pub fn baru(a: Pantauan, catatan: PathBuf) -> Rc<Pantau> {
        let lama = fs::read_to_string(&catatan).unwrap_or_default();
        let (sidik, berubah) = lama.trim().split_once(' ').and_then(|(s, b)| Some((u128::from_str_radix(s, 16).ok()?, b.parse().ok()?))).unwrap_or((0, 0));
        Rc::new(Pantau { a, terus: Terus::default(), catatan, sidik: Cell::new(sidik), berubah: Cell::new(berubah), dicek: Cell::new(0), sehat: Cell::new(false), sedang: RefCell::new(None) })
    }
    /// true kalau sumbernya terbukti tidak berubah sejak `waktu`. Kalau sumber tidak bisa dibaca jawabannya false, jadi kembali ke aturan biasa.
    pub async fn tetap_sejak(self: &Rc<Self>, waktu: u32) -> bool {
        if kini().saturating_sub(waktu) > self.a.maks { return false; }
        if kini().saturating_sub(self.dicek.get()) >= TIAP {
            let ada = self.sedang.borrow().clone();
            let n = ada.unwrap_or_else(|| {
                // Dikerjakan terpisah, supaya peminta yang pergi tidak menghentikannya di tengah jalan.
                let (n, s) = (Rc::new(Notify::new()), self.clone());
                *self.sedang.borrow_mut() = Some(n.clone());
                spawn_local(async move { s.periksa().await; if let Some(n) = s.sedang.take() { n.notify_waiters(); } });
                n
            });
            if timeout(Duration::from_secs(3), n.notified()).await.is_err() { return false; }
        }
        self.sehat.get() && waktu > self.berubah.get().saturating_add(JEDA)
    }
    async fn periksa(&self) {
        let hasil = timeout(Duration::from_secs(15), self.ambil()).await.unwrap_or(Err("terlalu lama menjawab".into()));
        let pertama = self.dicek.replace(kini()) == 0;
        match hasil {
            Ok(s) => {
                self.sehat.set(true);
                if s == self.sidik.replace(s) { return; }
                self.berubah.set(kini());
                let _ = fs::write(&self.catatan, format!("{s:x} {}", self.berubah.get()));
            }
            Err(e) => if self.sehat.replace(false) || pertama { eprintln!("pantauan {} tidak bisa dibaca, umur halaman kembali ke aturan biasa: {e}", self.a.asal.nama); },
        }
    }
    async fn ambil(&self) -> Result<u128, String> {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, HeaderValue::from_str(&self.a.asal.host()).map_err(|e| e.to_string())?);
        h.insert(header::ACCEPT_ENCODING, HeaderValue::from_static("gzip"));
        h.insert(header::USER_AGENT, HeaderValue::from_static("azzuranext"));
        h.extend(self.a.tajuk.iter().cloned());
        let mut p = Request::new(Badan::kosong());
        (*p.uri_mut(), *p.headers_mut()) = (self.a.jalur.parse().map_err(|_| "alamat tidak sah".to_owned())?, h);
        let (k, b) = self.terus.minta(&self.a.asal, p).await?.into_parts();
        if k.status != StatusCode::OK { return Err(format!("dijawab {}", k.status.as_u16())); }
        let b = kumpul_semua(b, 4 << 20).await.map_err(|e| e.to_string())?;
        if k.headers.get(header::CONTENT_ENCODING).is_some_and(|v| v == "gzip") { Ok(sidik_isi(&padat::gunzip(&b, 16 << 20).ok_or("isi rusak")?, &self.a.abaikan)) } else { Ok(sidik_isi(&b, &self.a.abaikan)) }
    }
}

/// Sidik isi tanpa kunci yang diabaikan, misalnya jumlah pembaca. Yang bukan JSON disidik apa adanya.
fn sidik_isi(b: &[u8], abaikan: &[String]) -> u128 {
    fn buang(v: &mut Value, abaikan: &[String]) {
        match v {
            Value::Object(o) => { o.retain(|k, _| !abaikan.iter().any(|a| a == k)); o.values_mut().for_each(|v| buang(v, abaikan)); }
            Value::Array(a) => a.iter_mut().for_each(|v| buang(v, abaikan)),
            _ => {}
        }
    }
    match serde_json::from_slice::<Value>(b) { Ok(mut v) => { buang(&mut v, abaikan); kunci::sidik(v.to_string().as_bytes()) } Err(_) => kunci::sidik(b) }
}

#[cfg(test)]
mod uji {
    use super::*;
    #[test]
    fn sidik_mengabaikan() {
        let a = vec!["meta".to_owned(), "modified".to_owned()];
        let s = |t: &str| sidik_isi(t.as_bytes(), &a);
        assert_eq!(s(r#"[{"id":1,"meta":{"v":1},"modified":"a","dalam":[{"meta":1}]}]"#), s(r#"[{"id":1, "dalam":[{}],"meta":{"v":9},"modified":"b"}]"#));
        assert_ne!(s(r#"[{"id":1,"judul":"a"}]"#), s(r#"[{"id":1,"judul":"b"}]"#));
        assert_ne!(s("<rss>1"), s("<rss>2"));
    }
}
