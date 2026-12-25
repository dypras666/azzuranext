//! Penerusan ke server lain lewat HTTP atau HTTPS, supaya Node tidak perlu bangun hanya untuk menyampaikan pesan.
use crate::{atur::Asal, badan::Badan};
use hyper::{Request, Response, body::{Body, Incoming}, client::conn::http1::{self, SendRequest}};
use hyper_util::rt::TokioIo;
use std::{cell::RefCell, collections::HashMap, net::{IpAddr, Ipv6Addr, SocketAddr, ToSocketAddrs}, rc::Rc, sync::Arc, time::{Duration, Instant}};
use tokio::{io::{AsyncRead, AsyncWrite}, net::TcpStream, sync::Semaphore, task::{spawn_blocking, spawn_local}, time::timeout};
use tokio_rustls::{TlsConnector, rustls::{ClientConfig, RootCertStore, pki_types::ServerName}};

type Kolam = Rc<RefCell<HashMap<String, Vec<(SendRequest<Badan>, Instant)>>>>;
const DIAM: Duration = Duration::from_secs(50);

/// `dns`: paling banyak dua pencarian alamat sekaligus. Utasnya dipakai bersama pembaca disk, jadi DNS yang macet tidak boleh menghabiskannya.
pub struct Terus { tls: RefCell<Option<TlsConnector>>, kolam: Kolam, dns: Arc<Semaphore> }
impl Default for Terus { fn default() -> Terus { Terus { tls: Default::default(), kolam: Default::default(), dns: Arc::new(Semaphore::new(2)) } } }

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
        let nama = format!("{}{}{}", asal.host(), if asal.tls { "s" } else { "" }, if asal.umum { "u" } else { "" });
        let jawab = |j: Response<Incoming>, kirim| { let jaga = Kembali { kirim: Some(kirim), nama: nama.clone(), kolam: self.kolam.clone() }; j.map(|sisa| Badan::Alir { awal: None, sisa, jaga: Some(Box::new(jaga)) }) };
        // Jawabannya baru datang setelah seluruh kiriman sampai, jadi unggahan dari jaringan pelan diberi waktu lebih lama.
        let batas = Duration::from_secs(if p.body().is_end_stream() { 20 } else { 600 });
        loop {
            let ada = self.kolam.borrow_mut().get_mut(&nama).and_then(Vec::pop);
            let Some((mut k, sejak)) = ada else { break };
            if k.is_closed() || sejak.elapsed() > DIAM { continue; }
            match timeout(batas, k.try_send_request(p)).await.map_err(|_| "server asal terlalu lama menjawab".to_owned())? {
                Ok(j) => return Ok(jawab(j, k)),
                // sambungan lama ternyata sudah ditutup sebelum permintaannya terkirim: aman diulang
                Err(mut e) => match e.take_message() { Some(x) => p = x, None => return Err(e.into_error().to_string()) },
            }
        }
        let mut k = timeout(Duration::from_secs(10), self.sambung(asal)).await.map_err(|_| "server asal tidak bisa dihubungi".to_owned())??;
        let j = timeout(batas, k.send_request(p)).await.map_err(|_| "server asal terlalu lama menjawab".to_owned())?.map_err(|e| e.to_string())?;
        Ok(jawab(j, k))
    }
    async fn alamat(&self, asal: &Asal) -> std::io::Result<Vec<SocketAddr>> {
        if let Ok(ip) = asal.nama.parse::<IpAddr>() { return Ok(vec![(ip, asal.port).into()]); }
        let (izin, nama, port) = (self.dns.clone().acquire_owned().await.map_err(std::io::Error::other)?, asal.nama.clone(), asal.port);
        spawn_blocking(move || { let _izin = izin; (nama.as_str(), port).to_socket_addrs().map(Iterator::collect) }).await?
    }
    async fn sambung(&self, asal: &Asal) -> Result<SendRequest<Badan>, String> {
        let salah = |e: std::io::Error| format!("{}: {e}", asal.nama);
        let alamat = self.alamat(asal).await.map_err(salah)?;
        // alamat dari pengunjung tidak boleh dipakai untuk mengintip jaringan di balik server ini
        if asal.umum && alamat.iter().any(|a| !umum(a.ip())) { return Err(format!("{} menunjuk ke jaringan dalam", asal.nama)); }
        let s = TcpStream::connect(&alamat[..]).await.map_err(salah)?;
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
/// Alamat IP yang memang berada di internet, bukan jaringan dalam atau rentang khusus.
fn umum(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let [x, y, z, _] = a.octets();
            !(x == 0 || x >= 224 || a.is_private() || a.is_loopback() || a.is_link_local() || a.is_documentation() || x == 100 && y & 0xc0 == 64 || x == 192 && y == 0 && z == 0 || x == 192 && y == 88 && z == 99 || x == 198 && y & 0xfe == 18)
        }
        IpAddr::V6(a) => match a.to_ipv4_mapped() {
            Some(b) => umum(IpAddr::V4(b)),
            None => umum6(a),
        },
    }
}
/// Hanya 2000::/3, tanpa Teredo dan sejenisnya, 6to4, dan rentang dokumentasi.
fn umum6(a: Ipv6Addr) -> bool { let s = a.segments(); s[0] & 0xe000 == 0x2000 && !(s[0] == 0x2001 && (s[1] < 0x200 || s[1] == 0xdb8)) && s[0] != 0x2002 && !(s[0] == 0x3fff && s[1] < 0x1000) }

async fn jabat(s: impl AsyncRead + AsyncWrite + Unpin + 'static) -> Result<SendRequest<Badan>, String> {
    let (k, sambungan) = http1::Builder::new().max_buf_size(65536).handshake(TokioIo::new(s)).await.map_err(|e| e.to_string())?;
    spawn_local(async move { let _ = sambungan.await; });
    Ok(k)
}

#[cfg(test)]
mod uji {
    use super::*;
    #[test]
    fn jaringan_dalam() {
        for a in ["8.8.8.8", "172.32.0.1", "100.128.0.1", "2606:4700::1", "2a00:1450::1", "::ffff:8.8.8.8"] { assert!(umum(a.parse().unwrap()), "{a}"); }
        for a in ["127.0.0.1", "10.0.0.1", "192.168.1.1", "172.16.0.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "224.0.0.1", "255.255.255.255", "192.0.2.1", "198.18.0.1", "::1", "::", "fe80::1", "fd00::1", "ff02::1", "::ffff:127.0.0.1", "64:ff9b::7f00:1", "2002:7f00:1::", "2001::1", "2001:db8::1"] { assert!(!umum(a.parse().unwrap()), "{a}"); }
    }
}
