//! Penerusan ke server lain lewat HTTP atau HTTPS, supaya Node tidak perlu bangun hanya untuk menyampaikan pesan.
use crate::{atur::Asal, badan::Badan};
use hyper::{Request, Response, body::Incoming, client::conn::http1::{self, SendRequest}};
use hyper_util::rt::TokioIo;
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc, time::{Duration, Instant}};
use tokio::{io::{AsyncRead, AsyncWrite}, net::TcpStream, task::spawn_local, time::timeout};
use tokio_rustls::{TlsConnector, rustls::{ClientConfig, RootCertStore, pki_types::ServerName}};

type Kolam = Rc<RefCell<HashMap<String, Vec<(SendRequest<Badan>, Instant)>>>>;
const DIAM: Duration = Duration::from_secs(50);

#[derive(Default)]
pub struct Terus { tls: RefCell<Option<TlsConnector>>, kolam: Kolam }

/// Sambungan dikembalikan ke kolam setelah isi jawabannya habis dibaca.
struct Kembali { kirim: Option<SendRequest<Badan>>, nama: String, kolam: Kolam }
impl Drop for Kembali {
    fn drop(&mut self) {
        let (Some(mut k), nama, kolam) = (self.kirim.take(), std::mem::take(&mut self.nama), self.kolam.clone()) else { return };
        spawn_local(async move {
            if timeout(Duration::from_secs(5), k.ready()).await.is_ok_and(|r| r.is_ok()) {
                let mut m = kolam.borrow_mut();
                m.retain(|_, v| { v.retain(|(k, t)| !k.is_closed() && t.elapsed() < DIAM); !v.is_empty() });
                let v = m.entry(nama).or_default();
                if v.len() < 4 { v.push((k, Instant::now())); }
            }
        });
    }
}

impl Terus {
    pub async fn minta(&self, asal: &Asal, mut p: Request<Badan>) -> Result<Response<Badan>, String> {
        let nama = format!("{}{}", asal.host(), if asal.tls { "s" } else { "" });
        let jawab = |j: Response<Incoming>, kirim| { let jaga = Kembali { kirim: Some(kirim), nama: nama.clone(), kolam: self.kolam.clone() }; j.map(|sisa| Badan::Alir { awal: None, sisa, jaga: Some(Box::new(jaga)) }) };
        loop {
            let ada = self.kolam.borrow_mut().get_mut(&nama).and_then(Vec::pop);
            let Some((mut k, sejak)) = ada else { break };
            if k.is_closed() || sejak.elapsed() > DIAM { continue; }
            match timeout(Duration::from_secs(20), k.try_send_request(p)).await.map_err(|_| "server asal terlalu lama menjawab".to_owned())? {
                Ok(j) => return Ok(jawab(j, k)),
                // sambungan lama ternyata sudah ditutup sebelum permintaannya terkirim: aman diulang
                Err(mut e) => match e.take_message() { Some(x) => p = x, None => return Err(e.into_error().to_string()) },
            }
        }
        let mut k = timeout(Duration::from_secs(10), self.sambung(asal)).await.map_err(|_| "server asal tidak bisa dihubungi".to_owned())??;
        let j = timeout(Duration::from_secs(20), k.send_request(p)).await.map_err(|_| "server asal terlalu lama menjawab".to_owned())?.map_err(|e| e.to_string())?;
        Ok(jawab(j, k))
    }
    async fn sambung(&self, asal: &Asal) -> Result<SendRequest<Badan>, String> {
        let s = TcpStream::connect((asal.nama.as_str(), asal.port)).await.map_err(|e| format!("{}: {e}", asal.nama))?;
        let _ = s.set_nodelay(true);
        if !asal.tls { return jabat(s).await; }
        let tls = self.tls.borrow_mut().get_or_insert_with(|| {
            let akar = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
            let mut c = ClientConfig::builder().with_root_certificates(akar).with_no_client_auth();
            c.alpn_protocols = vec![b"http/1.1".to_vec()];
            TlsConnector::from(Arc::new(c))
        }).clone();
        jabat(tls.connect(ServerName::try_from(asal.nama.clone()).map_err(|e| e.to_string())?, s).await.map_err(|e| format!("TLS {}: {e}", asal.nama))?).await
    }
}
async fn jabat(s: impl AsyncRead + AsyncWrite + Unpin + 'static) -> Result<SendRequest<Badan>, String> {
    let (k, sambungan) = http1::Builder::new().max_buf_size(65536).handshake(TokioIo::new(s)).await.map_err(|e| e.to_string())?;
    spawn_local(async move { let _ = sambungan.await; });
    Ok(k)
}
