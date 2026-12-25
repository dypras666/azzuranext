//! azzuranext: pelayan untuk Next.js standalone di STB arm64.
//! Rust yang melayani semua pengunjung, Node hanya bangun saat ada halaman yang harus disusun.
mod angka;
mod atur;
mod badan;
mod berkas;
mod foto;
mod gambar;
mod jalur;
mod kunci;
mod layan;
mod mesin;
mod padat;
mod pantau;
mod rute;
mod sidik;
mod simpan;
mod tajuk;
mod terus;

use hyper::{server::conn::http1, service::service_fn};
use hyper_util::rt::{TokioIo, TokioTimer};
use std::{cell::Cell, io, path::Path, pin::{Pin, pin}, process::ExitCode, rc::Rc, task::{Context, Poll}, time::{Duration, Instant}};
use tokio::{io::{AsyncRead, AsyncWrite, ReadBuf}, net::{TcpListener, TcpStream}, sync::Notify, task::{LocalSet, spawn_local}, time::{Sleep, sleep}};

const SAMBUNGAN_MAKS: usize = 512;
/// Selama ini pembaca boleh berhenti mengambil jawabannya.
const SABAR: Duration = Duration::from_secs(120);

/// Sambungan yang diputus kalau pembacanya berhenti terlalu lama. Tanpa ini ia menahan RAM dan satu jatah sambungan selamanya.
struct Sabar { s: TcpStream, batas: Option<Pin<Box<Sleep>>> }
impl Sabar {
    fn hitung<T>(&mut self, cx: &mut Context<'_>, p: Poll<io::Result<T>>) -> Poll<io::Result<T>> {
        if p.is_ready() { self.batas = None; return p; }
        if self.batas.get_or_insert_with(|| Box::pin(sleep(SABAR))).as_mut().poll(cx).is_ready() { Poll::Ready(Err(io::ErrorKind::TimedOut.into())) } else { p }
    }
}
/// Antrean kirim di kernel dibatasi 128 KB per sambungan. RAM-nya hemat, dan pembaca yang pelan segera terlihat masih bergerak.
#[cfg(target_os = "linux")]
fn batasi_antrean(s: &TcpStream) {
    let n: libc::c_int = 131072;
    unsafe { libc::setsockopt(std::os::fd::AsRawFd::as_raw_fd(s), libc::IPPROTO_TCP, libc::TCP_NOTSENT_LOWAT, (&raw const n).cast(), size_of::<libc::c_int>() as _); }
}
#[cfg(not(target_os = "linux"))]
fn batasi_antrean(_: &TcpStream) {}
impl AsyncRead for Sabar { fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, b: &mut ReadBuf<'_>) -> Poll<io::Result<()>> { Pin::new(&mut self.s).poll_read(cx, b) } }
impl AsyncWrite for Sabar {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, b: &[u8]) -> Poll<io::Result<usize>> { let p = Pin::new(&mut self.s).poll_write(cx, b); self.hitung(cx, p) }
    fn poll_write_vectored(mut self: Pin<&mut Self>, cx: &mut Context<'_>, b: &[io::IoSlice<'_>]) -> Poll<io::Result<usize>> { let p = Pin::new(&mut self.s).poll_write_vectored(cx, b); self.hitung(cx, p) }
    fn is_write_vectored(&self) -> bool { self.s.is_write_vectored() }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> { Pin::new(&mut self.s).poll_flush(cx) }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> { Pin::new(&mut self.s).poll_shutdown(cx) }
}

fn main() -> ExitCode {
    let folder = std::env::args().nth(1).unwrap_or(".".into());
    if folder == "--versi" { println!("azzuranext {}", env!("CARGO_PKG_VERSION")); return ExitCode::SUCCESS; }
    let hasil = atur::Atur::baca(Path::new(&folder)).and_then(|a| {
        // Satu utas untuk semua urusan jaringan. Utas tambahan hanya ada sebentar untuk disk, gzip, foto, dan DNS.
        let r = tokio::runtime::Builder::new_current_thread().enable_all().max_blocking_threads(8).thread_stack_size(256 * 1024).thread_keep_alive(Duration::from_secs(5)).build().map_err(|e| e.to_string())?;
        LocalSet::new().block_on(&r, jalan(a))
    });
    match hasil {
        // keluar langsung: sisa tugas hanya simpanan, dan Node sudah dimatikan
        Ok(()) => std::process::exit(0),
        Err(e) => { eprintln!("azzuranext berhenti: {e}"); ExitCode::FAILURE }
    }
}

async fn jalan(a: atur::Atur) -> Result<(), String> {
    let a = Rc::new(a);
    let dengar = TcpListener::bind((a.alamat.as_str(), a.port)).await.map_err(|e| format!("port {} tidak bisa dibuka: {e}", a.port))?;
    let simpanan = simpan::Simpanan::buka(&a.simpanan, &a.build, a.batas_disk).map_err(|e| format!("{} tidak bisa ditulis: {e}", a.simpanan.display()))?;
    let skrip = a.simpanan.join("masuk.cjs");
    for (nama, isi) in [("masuk.cjs", include_str!("masuk.cjs")), ("muat.cjs", include_str!("muat.cjs")), ("tambal.cjs", include_str!("tambal.cjs")), ("ingat.cjs", include_str!("ingat.cjs")), ("terusan.mjs", include_str!("terusan.mjs"))] {
        let p = a.simpanan.join(nama);
        // ditulis hanya kalau berubah, supaya microSD tidak kerja sia-sia
        if std::fs::read(&p).ok().as_deref() != Some(isi.as_bytes()) { std::fs::write(&p, isi).map_err(|e| format!("{} tidak bisa ditulis: {e}", p.display()))?; }
    }
    let angka = Rc::new(angka::Angka::default());
    let mesin = mesin::Mesin::baru(a.clone(), angka.clone(), skrip, simpanan.folder().join("kode"));
    let p = layan::Pelayan::baru(a.clone(), simpanan, mesin, angka);
    println!("azzuranext {} melayani {} di port {}: {} berkas statis, build {}", env!("CARGO_PKG_VERSION"), a.akar.display(), a.port, p.jumlah_berkas(), a.build);
    if a.lewat_penengah("/") { println!("middleware berlaku untuk semua halaman, jadi halaman tidak disimpan"); }

    let (tutup, jumlah) = (Rc::new(Notify::new()), Rc::new(Cell::new(0usize)));
    let sejak = Rc::new(Cell::new(Instant::now()));
    spawn_local(berkala(p.clone(), sejak.clone()));
    let mut henti = pin!(sinyal(p.clone(), sejak));
    loop {
        let s = tokio::select! { r = dengar.accept() => match r { Ok((s, _)) => s, Err(_) => { sleep(Duration::from_millis(100)).await; continue; } }, _ = &mut henti => break };
        if jumlah.get() >= SAMBUNGAN_MAKS { continue; }
        let _ = s.set_nodelay(true);
        batasi_antrean(&s);
        jumlah.set(jumlah.get() + 1);
        let (p, tutup, jumlah) = (p.clone(), tutup.clone(), jumlah.clone());
        spawn_local(async move {
            let layani = service_fn(move |r| p.clone().layani(r));
            // Batas waktu ini juga berlaku saat sambungan menganggur. Lebih lama dari proxy di depan (90 detik) supaya bukan kita yang menutup duluan.
            let mut c = pin!(http1::Builder::new().timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(120)).max_buf_size(65536).serve_connection(TokioIo::new(Sabar { s, batas: None }), layani));
            let selesai = tokio::select! { _ = c.as_mut() => true, _ = tutup.notified() => false };
            if !selesai { c.as_mut().graceful_shutdown(); let _ = c.await; }
            jumlah.set(jumlah.get() - 1);
        });
    }
    println!("menutup, menunggu {} sambungan selesai", jumlah.get());
    drop(dengar);
    tutup.notify_waiters();
    let mulai = Instant::now();
    while jumlah.get() > 0 && mulai.elapsed() < Duration::from_secs(5) { sleep(Duration::from_millis(50)).await; }
    p.mesin.tutup().await;
    Ok(())
}

/// Pekerjaan ringan tiap menit, dan satu baris ringkasan tiap jam.
async fn berkala(p: Rc<layan::Pelayan>, sejak: Rc<Cell<Instant>>) {
    loop {
        sleep(Duration::from_secs(60)).await;
        p.simpanan.lunasi();
        if sejak.get().elapsed() >= Duration::from_secs(3600) { ringkas(&p, sejak.get()); p.angka.nol(); p.simpanan.ditulis.set(0); sejak.set(Instant::now()); }
    }
}
fn ringkas(p: &layan::Pelayan, sejak: Instant) {
    p.angka.ditulis.set(p.simpanan.ditulis.get());
    let (n, b) = p.simpanan.jumlah();
    println!("{}; Node {}; simpanan {n} jawaban, {} MB", p.angka.ringkas(sejak), p.mesin.keterangan(), b / 1048576);
}

#[cfg(unix)]
async fn sinyal(p: Rc<layan::Pelayan>, sejak: Rc<Cell<Instant>>) {
    use tokio::signal::unix::{SignalKind, signal};
    let ambil = |k| signal(k).expect("sinyal tidak bisa didaftarkan");
    let (mut term, mut int, mut hup, mut usr1, mut usr2) = (ambil(SignalKind::terminate()), ambil(SignalKind::interrupt()), ambil(SignalKind::hangup()), ambil(SignalKind::user_defined1()), ambil(SignalKind::user_defined2()));
    loop {
        tokio::select! {
            _ = term.recv() => return, _ = int.recv() => return,
            _ = hup.recv() => { p.simpanan.basikan(); println!("semua simpanan ditandai basi, disusun ulang saat diminta"); }
            _ = usr1.recv() => ringkas(&p, sejak.get()),
            // dikirim Node saat aplikasi memanggil revalidateTag atau revalidatePath
            _ = usr2.recv() => p.simpanan.hanguskan(),
        }
    }
}
#[cfg(not(unix))]
async fn sinyal(_: Rc<layan::Pelayan>, _: Rc<Cell<Instant>>) { let _ = tokio::signal::ctrl_c().await; }
