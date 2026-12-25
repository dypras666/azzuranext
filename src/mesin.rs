//! Mengurus proses Node: dinyalakan saat ada halaman yang harus disusun, dimatikan saat sepi, dan diganti kalau RAM-nya membengkak.
use crate::{angka::{Angka, tambah}, atur::Atur, badan::{Arus, Badan, DIAM, kumpul_semua, tunggu}};
use hyper::{Method, Request, Response, body::{Body, Incoming}, client::conn::http1, header::{CONNECTION, CONTENT_TYPE, HeaderValue}};
use hyper_util::rt::TokioIo;
use std::{cell::{Cell, RefCell}, hash::{BuildHasher, RandomState}, path::PathBuf, process::Stdio, rc::Rc, sync::Arc, time::{Duration, Instant}};
use tokio::{net::TcpStream, process::{Child, Command}, sync::{Notify, OwnedSemaphorePermit, Semaphore}, task::spawn_local, time::{sleep, timeout}};

const DETIK: Duration = Duration::from_secs(1);
/// Kiriman sampai sebesar ini ditampung dulu di RAM.
const KECIL: u64 = 65536;

fn kosong(port: u16) -> bool { std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() }
/// Port untuk Node. Diambil di bawah rentang yang dibagikan sistem untuk sambungan keluar (di Linux mulai 32768),
/// karena di sana port yang baru saja kosong bisa direbut sambungan lain sebelum Node sempat membukanya.
/// `selain`: port pelayan ini sendiri. Di Windows port itu tampak kosong, karena alamatnya berbeda.
fn cari_port(acak: u64, selain: u16) -> Option<u16> { (0..100).map(|i| 20_000 + (acak.wrapping_add(i * 101) % 12_000) as u16).find(|p| *p != selain && kosong(*p)) }

pub struct Hidup { pub port: u16, pub pid: u32, pub jalan: Cell<u32>, pub terakhir: Cell<Instant> }
enum Keadaan { Tidur, Bangun, Siap(Rc<Hidup>), Rusak(Instant) }

pub struct Mesin {
    atur: Rc<Atur>,
    angka: Rc<Angka>,
    skrip: PathBuf,
    /// Tempat kode JavaScript yang sudah dikompilasi, supaya Node lebih cepat bangun.
    kode: PathBuf,
    keadaan: RefCell<Keadaan>,
    kabar: Notify,
    izin: Arc<Semaphore>,
    izin_bot: Arc<Semaphore>,
    /// Untuk kiriman besar seperti unggahan. Pengirim yang lambat tidak boleh menghabiskan semua izin.
    izin_isi: Arc<Semaphore>,
    mengganti: Cell<bool>,
    boleh_ganti: Cell<Instant>,
    gagal: Cell<u32>,
    macet: Cell<u32>,
    /// Banyaknya penyegaran yang menunggu. Node tidak dimatikan selama masih ada.
    pub menunggu: Cell<usize>,
    tutup: Cell<bool>,
}

/// Satu permintaan yang sedang dikerjakan Node. Hitungannya turun sendiri, juga kalau pemintanya pergi sebelum dijawab.
struct Jalan(Rc<Hidup>);
impl Jalan { fn baru(h: &Rc<Hidup>) -> Jalan { h.jalan.set(h.jalan.get() + 1); Jalan(h.clone()) } }
impl Drop for Jalan { fn drop(&mut self) { self.0.jalan.set(self.0.jalan.get() - 1); self.0.terakhir.set(Instant::now()); } }

/// Dipegang selama satu permintaan ke Node berjalan, termasuk selagi isinya masih mengalir ke peminta.
pub struct Jaga { _jalan: Jalan, _izin: Rc<Cell<Vec<OwnedSemaphorePermit>>>, pub arus: Rc<Arus> }

/// Salinan untuk percobaan kedua. Hanya untuk permintaan baca tanpa isi.
fn salin(p: &Request<Badan>) -> Option<Request<Badan>> {
    if !matches!(*p.method(), Method::GET | Method::HEAD) || !matches!(p.body(), Badan::Penuh(None)) { return None; }
    let mut b = Request::new(Badan::kosong());
    (*b.method_mut(), *b.uri_mut(), *b.headers_mut()) = (p.method().clone(), p.uri().clone(), p.headers().clone());
    Some(b)
}
/// Err berisi pesannya, dan true kalau Node tidak juga menjawab.
async fn kirim(h: &Hidup, p: Request<Badan>) -> Result<Response<Incoming>, (String, bool)> {
    let s = TcpStream::connect(("127.0.0.1", h.port)).await.map_err(|e| (format!("Node tidak menjawab: {e}"), false))?;
    let _ = s.set_nodelay(true);
    let (mut kirim, sambungan) = http1::Builder::new().max_buf_size(65536).handshake(TokioIo::new(s)).await.map_err(|e| (e.to_string(), false))?;
    spawn_local(async move { let _ = sambungan.await; });
    let arus = p.body().arus();
    match tunggu(arus.as_deref(), DETIK * 60, kirim.send_request(p)).await {
        Ok(j) => j.map_err(|e| (format!("Node memutus sambungan: {e}"), false)),
        Err(node) => Err((if node { "Node terlalu lama menyusun halaman" } else { "kiriman pengunjung terputus" }.to_owned(), node)),
    }
}

impl Mesin {
    pub fn baru(atur: Rc<Atur>, angka: Rc<Angka>, skrip: PathBuf, kode: PathBuf) -> Rc<Mesin> {
        let [izin, izin_bot, izin_isi] = [atur.serentak, atur.serentak_bot, (atur.serentak / 2).max(1)].map(|n| Arc::new(Semaphore::new(n)));
        Rc::new(Mesin { atur, angka, skrip, kode, keadaan: RefCell::new(Keadaan::Tidur), kabar: Notify::new(), izin, izin_bot, izin_isi, mengganti: Cell::new(false), boleh_ganti: Cell::new(Instant::now()), gagal: Cell::new(0), macet: Cell::new(0), menunggu: Cell::new(0), tutup: Cell::new(false) })
    }
    pub fn siap(&self) -> bool { matches!(&*self.keadaan.borrow(), Keadaan::Siap(_)) }
    pub fn keterangan(&self) -> String { match &*self.keadaan.borrow() { Keadaan::Siap(h) => format!("hidup, {} MB", ram(h.pid) / 1024), Keadaan::Tidur => "tidur".into(), Keadaan::Bangun => "sedang bangun".into(), Keadaan::Rusak(_) => "gagal menyala".into() } }

    async fn bangunkan(self: &Rc<Self>) -> Result<Rc<Hidup>, String> {
        let batas = Instant::now() + Duration::from_secs(45);
        loop {
            let kabar = self.kabar.notified();
            tokio::pin!(kabar);
            kabar.as_mut().enable();
            let nyalakan = match &*self.keadaan.borrow() {
                Keadaan::Siap(h) => return Ok(h.clone()),
                Keadaan::Bangun => false,
                Keadaan::Rusak(sampai) if Instant::now() < *sampai => return Err("Node gagal menyala, dicoba lagi sebentar".into()),
                Keadaan::Tidur | Keadaan::Rusak(_) => true,
            };
            if self.tutup.get() { return Err("sedang ditutup".into()); }
            if nyalakan { *self.keadaan.borrow_mut() = Keadaan::Bangun; spawn_local(self.clone().jalankan()); }
            timeout(batas.saturating_duration_since(Instant::now()), kabar).await.map_err(|_| "Node terlalu lama menyala".to_owned())?;
        }
    }

    fn perintah(&self, port: u16) -> Command {
        let a = &self.atur;
        let mut c = Command::new(&a.node);
        c.args(&a.opsi_node).arg(&self.skrip).current_dir(&a.akar).envs(a.lingkungan.iter().map(|(k, v)| (k, v)))
            .env("PORT", port.to_string()).env("HOSTNAME", "127.0.0.1").env("AZN_AKAR", &a.akar).env("AZN_DIST", &a.nama_dist).env("AZN_KODE", &self.kode)
            .env("AZN_SEBELUM", serde_json::Value::from(a.sebelum.clone()).to_string()).env("AZN_TAMBAL", if a.tambal { "1" } else { "0" })
            .stdin(Stdio::null()).kill_on_drop(true);
        // Bekas olah gambar segera dikembalikan ke sistem. Tanpa ini RAM Node membengkak sekitar dua kali lipat.
        for (k, v) in [("MALLOC_ARENA_MAX", "1"), ("MALLOC_TRIM_THRESHOLD_", "131072"), ("MALLOC_MMAP_THRESHOLD_", "131072"), ("VIPS_CONCURRENCY", "1"), ("UV_THREADPOOL_SIZE", "2")] { if std::env::var_os(k).is_none() && !a.lingkungan.iter().any(|x| x.0 == k) { c.env(k, v); } }
        // Node ikut mati kalau pelayan ini mati mendadak
        #[cfg(target_os = "linux")]
        unsafe { c.pre_exec(|| { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL); Ok(()) }); }
        c
    }

    /// Umur satu proses Node, dari menyala sampai berhenti.
    async fn jalankan(self: Rc<Self>) {
        let mulai = Instant::now();
        let hasil = async {
            let mut ulang = 0;
            'port: loop {
                let port = cari_port(RandomState::new().hash_one(ulang), self.atur.port).ok_or("tidak ada port kosong untuk Node")?;
                let mut anak = self.perintah(port).spawn().map_err(|e| format!("{} tidak bisa dijalankan: {e}", self.atur.node))?;
                loop {
                    if let Ok(Some(s)) = anak.try_wait() {
                        // port-nya keburu dipakai program lain
                        if ulang < 3 && !kosong(port) { ulang += 1; continue 'port; }
                        return Err(format!("Node berhenti sebelum siap ({s})"));
                    }
                    if TcpStream::connect(("127.0.0.1", port)).await.is_ok() { return Ok((anak, port)); }
                    if mulai.elapsed() > Duration::from_secs(40) { hentikan(&mut anak).await; return Err("Node tidak membuka port".into()); }
                    sleep(Duration::from_millis(30)).await;
                }
            }
        }.await;
        let mengganti = self.mengganti.replace(false);
        let (mut anak, port) = match hasil {
            Ok(x) => x,
            Err(e) => {
                let n = self.gagal.get().min(5);
                self.gagal.set(n + 1);
                eprintln!("{e}");
                // jaga-jaga kalau penyebabnya kode jadi yang rusak: percobaan berikutnya memuat dari berkas aslinya
                let _ = std::fs::remove_dir_all(&self.kode);
                // pengganti yang gagal tidak mengganggu Node yang masih melayani
                if !mengganti || !self.siap() { *self.keadaan.borrow_mut() = Keadaan::Rusak(Instant::now() + DETIK * (1 << n)); self.kabar.notify_waiters(); }
                return;
            }
        };
        self.gagal.set(0);
        tambah(&self.angka.nyala, 1);
        let saya = Rc::new(Hidup { port, pid: anak.id().unwrap_or(0), jalan: Cell::new(0), terakhir: Cell::new(Instant::now()) });
        println!("Node menyala dalam {} ms{}", mulai.elapsed().as_millis(), if mengganti { " (pengganti)" } else { "" });
        *self.keadaan.borrow_mut() = Keadaan::Siap(saya.clone());
        self.kabar.notify_waiters();

        let mut pensiun: Option<Instant> = None;
        let mut hitung = Instant::now();
        loop {
            let jeda = if pensiun.is_some() { DETIK / 5 } else { DETIK * 5 };
            tokio::select! {
                s = anak.wait() => {
                    if self.ini(&saya) {
                        if !self.tutup.get() { eprintln!("Node berhenti sendiri ({})", s.map_or_else(|e| e.to_string(), |s| s.to_string())); }
                        *self.keadaan.borrow_mut() = Keadaan::Tidur;
                    }
                    break;
                }
                _ = sleep(jeda) => {}
            }
            tambah(&self.angka.hidup_ms, hitung.elapsed().as_millis() as u64);
            hitung = Instant::now();
            if !self.ini(&saya) {
                let sejak = *pensiun.get_or_insert_with(Instant::now);
                if saya.jalan.get() == 0 || sejak.elapsed() > DETIK * 30 { hentikan(&mut anak).await; break; }
                continue;
            }
            // tutup() yang memintanya berhenti, dan anak.wait() di atas yang mencatat selesainya
            if self.tutup.get() { continue; }
            let sepi = saya.jalan.get() == 0 && self.menunggu.get() == 0;
            if sepi && saya.terakhir.get().elapsed().as_secs() >= self.atur.tidur {
                *self.keadaan.borrow_mut() = Keadaan::Tidur;
                println!("Node ditidurkan karena sepi, {} MB dilepas", ram(saya.pid) / 1024);
                hentikan(&mut anak).await;
                break;
            }
            let mb = ram(saya.pid) / 1024;
            if mb > self.atur.batas_ram && mulai.elapsed() > DETIK * 60 && Instant::now() > self.boleh_ganti.get() && !self.mengganti.replace(true) {
                // paling sering 10 menit sekali, supaya batas yang terlalu kecil tidak membuat CPU sibuk menyalakan Node
                self.boleh_ganti.set(Instant::now() + DETIK * 600);
                println!("RAM Node {mb} MB melewati {} MB, diganti yang baru", self.atur.batas_ram);
                spawn_local(self.clone().jalankan());
            }
        }
    }
    fn ini(&self, h: &Rc<Hidup>) -> bool { matches!(&*self.keadaan.borrow(), Keadaan::Siap(x) if Rc::ptr_eq(x, h)) }

    /// Meneruskan permintaan ke Node. Bot antre di jalur yang lebih sempit supaya pembaca tidak menunggu di belakangnya.
    pub async fn minta(self: &Rc<Self>, mut p: Request<Badan>, bot: bool) -> Result<(Response<Incoming>, Jaga), String> {
        let antre = async |s: &Arc<Semaphore>| timeout(DETIK * 40, s.clone().acquire_owned()).await.ok().and_then(Result::ok).ok_or("antrean ke Node penuh".to_owned());
        // Kiriman kecil seperti formulir ditampung dulu, supaya pengirim yang lambat tidak menahan izin siapa pun.
        if let Some(a) = p.body().arus() && p.body().size_hint().upper().is_some_and(|n| n <= KECIL) {
            let b = tunggu(Some(&a), DIAM, kumpul_semua(std::mem::replace(p.body_mut(), Badan::kosong()), KECIL as usize)).await;
            *p.body_mut() = Badan::isi(b.ok().and_then(Result::ok).ok_or("kiriman pengunjung terputus")?);
        }
        let mut izin = vec![];
        for (perlu, s) in [(bot, &self.izin_bot), (p.body().arus().is_some(), &self.izin_isi), (true, &self.izin)] { if perlu { izin.push(antre(s).await?); } }
        // Sambungan baru setiap kali: di loopback hampir gratis, dan tidak ada sambungan basi saat Node diganti. Untuk kiriman besar Node tidak diminta menutupnya,
        // karena penolakan dini (413) hilang kalau sambungannya ditutup selagi kirimannya masih ditulis.
        if p.body().arus().is_none() { p.headers_mut().insert(CONNECTION, HeaderValue::from_static("close")); }
        let mut cadangan = salin(&p);
        let (j, jalan) = loop {
            let hidup = self.bangunkan().await?;
            let jalan = Jalan::baru(&hidup);
            match kirim(&hidup, p).await {
                Ok(j) => { self.macet.set(0); break (j, jalan); }
                Err((e, macet)) => {
                    drop(jalan);
                    if macet { self.catat_macet(&hidup); return Err(e); }
                    // Node bisa saja baru mati. Permintaan tanpa isi aman diulang sekali di Node yang baru.
                    p = match cadangan.take() { Some(x) if self.sudah_ganti(&hidup).await => x, _ => return Err(e) };
                }
            }
        };
        // Siaran langsung (SSE) tidak pernah habis dan hampir tidak memakai CPU.
        if j.headers().get(CONTENT_TYPE).is_some_and(|v| v.as_bytes().starts_with(b"text/event-stream")) { izin.clear(); }
        let (izin, arus) = (Rc::new(Cell::new(izin)), Rc::new(Arus::default()));
        let (pinjaman, a) = (Rc::downgrade(&izin), arus.clone());
        // Izinnya dilepas lebih dulu kalau yang ditunggu tinggal pembacanya, atau kalau alirannya sudah semenit.
        spawn_local(async move {
            for n in 1..=6 {
                sleep(DETIK * 10).await;
                let Some(x) = pinjaman.upgrade() else { return };
                if n == 6 || !a.menunggu.get() { x.take(); return; }
            }
        });
        Ok((j, Jaga { _jalan: jalan, _izin: izin, arus }))
    }
    async fn sudah_ganti(&self, h: &Rc<Hidup>) -> bool {
        for _ in 0..25 { if !self.ini(h) { return true; } sleep(Duration::from_millis(20)).await; }
        false
    }
    /// Node yang tiga kali berturut-turut tidak menjawab dianggap macet. Pengurusnya akan mematikannya, dan yang baru dinyalakan.
    fn catat_macet(&self, h: &Rc<Hidup>) {
        self.macet.set(self.macet.get() + 1);
        if self.macet.get() >= 3 && self.ini(h) { eprintln!("Node macet, diganti yang baru"); self.macet.set(0); *self.keadaan.borrow_mut() = Keadaan::Tidur; }
    }

    /// Node ditunggu sampai selesai menutup diri, karena saat itulah kode jadinya ditulis. Kalau pelayan ini keluar duluan, Node langsung dimatikan kernel.
    pub async fn tutup(self: &Rc<Self>) {
        self.tutup.set(true);
        let mut diminta = false;
        for n in 0..200 {
            let h = match &*self.keadaan.borrow() { Keadaan::Siap(h) => h.clone(), _ => return };
            // penyusunan yang masih berjalan diberi waktu sedetik, tetapi aliran yang tidak berujung tidak ditunggu
            if !diminta && (h.jalan.get() == 0 || n >= 50) { matikan(h.pid); diminta = true; }
            sleep(DETIK / 50).await;
        }
    }
}

async fn hentikan(anak: &mut Child) {
    if let Some(pid) = anak.id() { matikan(pid); }
    if timeout(DETIK * 4, anak.wait()).await.is_err() { let _ = anak.kill().await; }
}
#[cfg(unix)]
fn matikan(pid: u32) { if pid > 1 { unsafe { libc::kill(pid as i32, libc::SIGTERM); } } }
#[cfg(not(unix))]
fn matikan(_: u32) {}

/// RAM yang benar-benar dipakai proses (KB): halaman anonim, termasuk yang sedang dipindah ke swap.
fn ram(pid: u32) -> u64 {
    let s = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    s.lines().filter(|b| b.starts_with("RssAnon:") || b.starts_with("VmSwap:")).filter_map(|b| b.split_whitespace().nth(1)?.parse::<u64>().ok()).sum()
}

#[cfg(test)]
mod uji {
    use super::*;
    #[test]
    fn port_untuk_node() {
        for acak in [0, 7, u64::MAX] {
            let p = cari_port(acak, 0).unwrap();
            assert_ne!(cari_port(acak, p), Some(p), "port pelayan sendiri dilewati");
            assert!((20_000..32_000).contains(&p), "{p}");
            let _dipakai = std::net::TcpListener::bind(("127.0.0.1", p)).unwrap();
            assert_ne!(cari_port(acak, 0), Some(p), "yang sedang dipakai dilewati");
        }
    }
}
