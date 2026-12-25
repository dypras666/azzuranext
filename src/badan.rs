//! Isi jawaban: utuh di RAM, mengalir dari server lain, atau dibaca bertahap dari disk.
use bytes::Bytes;
use flate2::{Compression, write::GzEncoder};
use hyper::body::{Body, Frame, Incoming, SizeHint};
use std::{any::Any, io::Write, pin::Pin, task::{Context, Poll, ready}};
use tokio::sync::mpsc;

pub type Galat = Box<dyn std::error::Error + Send + Sync>;

pub enum Badan {
    Penuh(Option<Bytes>),
    /// `jaga` dilepas setelah isi habis atau peminta pergi: izin kembali, hitungan turun.
    Alir { awal: Option<Bytes>, sisa: Incoming, #[allow(dead_code)] jaga: Option<Box<dyn Any>> },
    Saluran { dari: mpsc::Receiver<Result<Bytes, std::io::Error>>, sisa: u64 },
    /// Isi yang dipadatkan sambil mengalir. `mesin` kosong berarti sudah selesai.
    Padat { dari: Box<Badan>, mesin: Option<Box<GzEncoder<Vec<u8>>>> },
}

impl Badan {
    pub fn padatkan(self) -> Badan { Badan::Padat { dari: Box::new(self), mesin: Some(Box::new(GzEncoder::new(Vec::with_capacity(16384), Compression::new(5)))) } }
    pub fn kosong() -> Badan { Badan::Penuh(None) }
    pub fn isi(b: impl Into<Bytes>) -> Badan { Badan::Penuh(Some(b.into())) }
}

impl Body for Badan {
    type Data = Bytes;
    type Error = Galat;
    fn poll_frame(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, Galat>>> {
        match self.get_mut() {
            Badan::Penuh(b) => Poll::Ready(b.take().filter(|b| !b.is_empty()).map(|b| Ok(Frame::data(b)))),
            Badan::Alir { awal, sisa, .. } => match awal.take() {
                Some(b) if !b.is_empty() => Poll::Ready(Some(Ok(Frame::data(b)))),
                _ => Pin::new(sisa).poll_frame(cx).map_err(Into::into),
            },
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
