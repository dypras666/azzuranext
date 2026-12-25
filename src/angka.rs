//! Hitungan ringan untuk ringkasan di log. Tidak ada catatan per pengunjung.
use std::{cell::Cell, time::Instant};

#[derive(Default)]
pub struct Angka {
    pub semua: Cell<u64>, pub berkas: Cell<u64>, pub simpanan: Cell<u64>, pub basi: Cell<u64>, pub alih: Cell<u64>, pub sama: Cell<u64>,
    pub disusun: Cell<u64>, pub disegarkan: Cell<u64>, pub tetap: Cell<u64>, pub lewat: Cell<u64>, pub asal: Cell<u64>, pub gagal: Cell<u64>,
    /// Halaman basi yang tidak jadi disusun karena sumbernya belum berubah, dan halaman baru yang tidak diberikan ke perayap.
    pub terpantau: Cell<u64>, pub ditolak: Cell<u64>,
    /// Foto yang dikecilkan sendiri, dan yang diteruskan utuh ke bot.
    pub gambar: Cell<u64>, pub foto: Cell<u64>,
    pub hidup_ms: Cell<u64>, pub nyala: Cell<u64>, pub ditulis: Cell<u64>,
}
pub fn tambah(c: &Cell<u64>, n: u64) { c.set(c.get() + n) }

impl Angka {
    pub fn ringkas(&self, sejak: Instant) -> String {
        let (s, dtk) = (self.semua.get(), sejak.elapsed().as_secs().max(1));
        let p = |c: &Cell<u64>| if s == 0 { 0 } else { c.get() * 100 / s };
        format!("{} menit: {s} permintaan, {}% simpanan ({}% basi), {}% berkas, {}% redirect, {} halaman disusun, {} disegarkan ({} tetap sama, {} batal karena sumbernya tetap), {} gambar dikecilkan, {} diteruskan utuh, {} lewat Node, {} ke server asal, {} gagal, {} perayap ditunda; Node hidup {}% waktu, {} kali nyala; {} MB ditulis",
            dtk / 60, p(&self.simpanan) + p(&self.basi), p(&self.basi), p(&self.berkas), p(&self.alih), self.disusun.get(), self.disegarkan.get(), self.tetap.get(), self.terpantau.get(), self.gambar.get(), self.foto.get(), self.lewat.get(), self.asal.get(), self.gagal.get(), self.ditolak.get(),
            (self.hidup_ms.get() / 10 / dtk).min(100), self.nyala.get(), self.ditulis.get() / 1048576)
    }
    pub fn nol(&self) { for c in [&self.semua, &self.berkas, &self.simpanan, &self.basi, &self.alih, &self.sama, &self.disusun, &self.disegarkan, &self.tetap, &self.lewat, &self.asal, &self.gagal, &self.terpantau, &self.ditolak, &self.gambar, &self.foto, &self.hidup_ms, &self.nyala, &self.ditulis] { c.set(0) } }
}
