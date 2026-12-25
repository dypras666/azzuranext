//! Isi jawaban: utuh di RAM, mengalir dari server lain, atau dibaca bertahap dari disk.
use bytes::Bytes;
use flate2::{Compression, write::GzEncoder};
use hyper::body::{Body, Frame, Incoming, SizeHint};
use std::{any::Any, cell::Cell, io::Write, pin::{Pin, pin}, rc::Rc, task::{Context, Poll, ready}, time::{Duration, Instant}};
use tokio::{sync::mpsc, time::timeout};

pub type Galat = Box<dyn std::error::Error + Send + Sync>;

/// Keadaan isi yang sedang mengalir, untuk membedakan sumber yang lambat dari penerima yang lambat.
pub struct Arus {
    /// Saat potongan terakhir lewat.
    gerak: Cell<Instant>,
    /// Penerimanya siap, jadi yang sedang ditunggu adalah sumbernya.
    pub menunggu: Cell<bool>,
    habis: Cell<bool>,
}
impl Default for Arus { fn default() -> Arus { Arus { gerak: Cell::new(Instant::now()), menunggu: Cell::new(true), habis: Cell::new(false) } } }

/// Pengirim yang diam selama ini dianggap terputus.
pub const DIAM: Duration = Duration::from_secs(30);
/// Menunggu jawaban paling lama `batas`, dihitung sejak seluruh kiriman sampai. Selagi kirimannya masih mengalir, yang dibatasi hanya diamnya.
/// Err(true): penjawabnya terlalu lama, juga kalau ia tidak mau membaca kirimannya. Err(false): pengirimnya berhenti di tengah jalan.
pub async fn tunggu<T>(kiriman: Option<&Arus>, batas: Duration, f: impl Future<Output = T>) -> Result<T, bool> {
    let (mut f, mulai) = (pin!(f), Instant::now());
    if let Some(a) = kiriman { a.gerak.set(mulai); }
    loop {
        let (sejak, boleh, penjawab) = match kiriman {
            Some(a) if a.habis.get() => (a.gerak.get(), batas, true),
            Some(a) if a.menunggu.get() => (a.gerak.get(), DIAM, false),
            Some(a) => (a.gerak.get(), batas.max(DIAM), true),
            None => (mulai, batas, true),
        };
        let Some(sisa) = boleh.checked_sub(sejak.elapsed()).filter(|s| !s.is_zero()) else { return Err(penjawab) };
        // ditengok lagi paling lama setelah `batas`, karena kirimannya bisa habis sewaktu-waktu
        if let Ok(x) = timeout(sisa.min(batas), &mut f).await { return Ok(x); }
    }
}

pub enum Badan {
    Penuh(Option<Bytes>),
    /// `jaga` dilepas setelah isi habis atau peminta pergi: izin kembali, hitungan turun.
    Alir { awal: Option<Bytes>, sisa: Incoming, arus: Option<Rc<Arus>>, #[allow(dead_code)] jaga: Option<Box<dyn Any>> },
    Saluran { dari: mpsc::Receiver<Result<Bytes, std::io::Error>>, sisa: u64 },
    /// Isi yang dipadatkan sambil mengalir. `mesin` kosong berarti sudah selesai.
    Padat { dari: Box<Badan>, mesin: Option<Box<GzEncoder<Vec<u8>>>> },
}

impl Badan {
    pub fn padatkan(self) -> Badan { Badan::Padat { dari: Box::new(self), mesin: Some(Box::new(GzEncoder::new(Vec::with_capacity(16384), Compression::new(5)))) } }
    pub fn kosong() -> Badan { Badan::Penuh(None) }
    pub fn isi(b: impl Into<Bytes>) -> Badan { Badan::Penuh(Some(b.into())) }
    /// Kiriman dari pengunjung.
    pub fn kiriman(sisa: Incoming) -> Badan { if sisa.is_end_stream() { Badan::kosong() } else { Badan::Alir { awal: None, sisa, arus: Some(Default::default()), jaga: None } } }
    pub fn arus(&self) -> Option<Rc<Arus>> { if let Badan::Alir { arus, .. } = self { arus.clone() } else { None } }
}

impl Body for Badan {
    type Data = Bytes;
    type Error = Galat;
    fn poll_frame(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, Galat>>> {
        match self.get_mut() {
            Badan::Penuh(b) => Poll::Ready(b.take().filter(|b| !b.is_empty()).map(|b| Ok(Frame::data(b)))),
            Badan::Alir { awal, sisa, arus, .. } => {
                let p = match awal.take() { Some(b) if !b.is_empty() => Poll::Ready(Some(Ok(Frame::data(b)))), _ => Pin::new(&mut *sisa).poll_frame(cx).map_err(Into::into) };
                if let Some(a) = arus {
                    a.menunggu.set(p.is_pending());
                    if p.is_ready() { a.gerak.set(Instant::now()); }
                    a.habis.set(matches!(p, Poll::Ready(None)) || sisa.is_end_stream());
                }
                p
            }
            Badan::Saluran { dari, sisa } => dari.poll_recv(cx).map(|x| x.map(|r| r.map(|b| { *sisa = sisa.saturating_sub(b.len() as u64); Frame::data(b) }).map_err(Into::into))),
            Badan::Padat { dari, mesin } => loop {
                let Some(g) = mesin else { return Poll::Ready(None) };
                match ready!(Pin::new(&mut **dari).poll_frame(cx)) {
                    Some(Err(e)) => return Poll::Ready(Some(Err(e))),
                    Some(Ok(f)) => {
                        let Ok(b) = f.into_data() else { continue };
                        // flush supaya potongan awal halaman langsung sampai ke browser
                        g.write_all(&b)?;
                        g.flush()?;
                        let h = std::mem::take(g.get_mut());
                        if !h.is_empty() { return Poll::Ready(Some(Ok(Frame::data(h.into())))); }
                    }
                    None => {
                        let h = mesin.take().map(|g| g.finish()).transpose()?.unwrap_or_default();
                        return Poll::Ready((!h.is_empty()).then(|| Ok(Frame::data(h.into()))));
                    }
                }
            },
        }
    }
    fn is_end_stream(&self) -> bool {
        match self {
            Badan::Penuh(b) => b.as_ref().is_none_or(Bytes::is_empty),
            Badan::Alir { awal, sisa, .. } => awal.as_ref().is_none_or(Bytes::is_empty) && sisa.is_end_stream(),
            Badan::Saluran { sisa, .. } => *sisa == 0,
            Badan::Padat { mesin, .. } => mesin.is_none(),
        }
    }
    fn size_hint(&self) -> SizeHint {
        match self {
            Badan::Penuh(b) => SizeHint::with_exact(b.as_ref().map_or(0, |b| b.len() as u64)),
            Badan::Alir { awal, sisa, .. } => {
                let (a, s) = (awal.as_ref().map_or(0, |b| b.len() as u64), sisa.size_hint());
                let mut h = SizeHint::new();
                h.set_lower(s.lower() + a);
                if let Some(u) = s.upper() { h.set_upper(u + a); }
                h
            }
            Badan::Saluran { sisa, .. } => SizeHint::with_exact(*sisa),
            Badan::Padat { .. } => SizeHint::new(),
        }
    }
}

/// Mengumpulkan isi yang mestinya kecil. Yang melebihi `batas` dianggap gagal.
pub async fn kumpul_semua(mut dari: Badan, batas: usize) -> Result<Bytes, Galat> {
    let mut b = bytes::BytesMut::new();
    while let Some(f) = std::future::poll_fn(|cx| Pin::new(&mut dari).poll_frame(cx)).await {
        if let Ok(d) = f?.into_data() { b.extend_from_slice(&d); }
        if b.len() > batas { return Err("isinya terlalu besar".into()); }
    }
    Ok(b.freeze())
}

/// Mengumpulkan isi sampai habis. Kalau melebihi `batas`, yang sudah terbaca dikembalikan bersama sisanya.
pub async fn kumpul(mut dari: Incoming, batas: usize) -> Result<Result<Bytes, (Bytes, Incoming)>, Galat> {
    let mut b = bytes::BytesMut::with_capacity(dari.size_hint().exact().unwrap_or(16384).min(batas as u64) as usize);
    while let Some(f) = std::future::poll_fn(|cx| Pin::new(&mut dari).poll_frame(cx)).await {
        if let Ok(d) = f?.into_data() { b.extend_from_slice(&d); }
        if b.len() > batas { return Ok(Err((b.freeze(), dari))); }
    }
    Ok(Ok(b.freeze()))
}
