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
use std::{cell::Cell, path::Path, pin::pin, process::ExitCode, rc::Rc, time::{Duration, Instant}};
use tokio::{net::TcpListener, sync::Notify, task::{LocalSet, spawn_local}, time::sleep};

const SAMBUNGAN_MAKS: usize = 512;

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
    for (nama, isi) in [("masuk.cjs", include_str!("masuk.cjs")), ("muat.cjs", include_str!("muat.cjs")), ("tambal.cjs", include_str!("tambal.cjs")), ("ingat.cjs", include_str!("ingat.cjs"))] {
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
    spawn_local(berkala(p.clone()));
    let mut henti = pin!(sinyal(p.clone()));
    loop {
        let s = tokio::select! { r = dengar.accept() => match r { Ok((s, _)) => s, Err(_) => { sleep(Duration::from_millis(100)).await; continue; } }, _ = &mut henti => break };
        if jumlah.get() >= SAMBUNGAN_MAKS { continue; }
        let _ = s.set_nodelay(true);
        jumlah.set(jumlah.get() + 1);
        let (p, tutup, jumlah) = (p.clone(), tutup.clone(), jumlah.clone());
        spawn_local(async move {
            let layani = service_fn(move |r| p.clone().layani(r));
            // Batas waktu ini juga berlaku saat sambungan menganggur. Lebih lama dari proxy di depan (90 detik) supaya bukan kita yang menutup duluan.
            let mut c = pin!(http1::Builder::new().timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(120)).max_buf_size(65536).serve_connection(TokioIo::new(s), layani));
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
async fn berkala(p: Rc<layan::Pelayan>) {
    let mut sejak = Instant::now();
    loop {
        sleep(Duration::from_secs(60)).await;
        p.simpanan.lunasi();
        if sejak.elapsed() >= Duration::from_secs(3600) { ringkas(&p, sejak); p.angka.nol(); sejak = Instant::now(); }
    }
}
fn ringkas(p: &layan::Pelayan, sejak: Instant) {
    p.angka.ditulis.set(p.simpanan.ditulis.replace(0));
    let (n, b) = p.simpanan.jumlah();
    println!("{}; Node {}; simpanan {n} jawaban, {} MB", p.angka.ringkas(sejak), p.mesin.keterangan(), b / 1048576);
}

#[cfg(unix)]
async fn sinyal(p: Rc<layan::Pelayan>) {
    use tokio::signal::unix::{SignalKind, signal};
    let mulai = Instant::now();
    let ambil = |k| signal(k).expect("sinyal tidak bisa didaftarkan");
    let (mut term, mut int, mut hup, mut usr1, mut usr2) = (ambil(SignalKind::terminate()), ambil(SignalKind::interrupt()), ambil(SignalKind::hangup()), ambil(SignalKind::user_defined1()), ambil(SignalKind::user_defined2()));
    loop {
        tokio::select! {
            _ = term.recv() => return, _ = int.recv() => return,
            _ = hup.recv() => { p.simpanan.basikan(); println!("semua simpanan ditandai basi, disusun ulang saat diminta"); }
            _ = usr1.recv() => ringkas(&p, mulai),
            // dikirim Node saat aplikasi memanggil revalidateTag atau revalidatePath
            _ = usr2.recv() => p.simpanan.hanguskan(),
        }
    }
}
#[cfg(not(unix))]
async fn sinyal(_: Rc<layan::Pelayan>) { let _ = tokio::signal::ctrl_c().await; }
