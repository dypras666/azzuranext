# azzuranext

[![Uji dan rilis](https://github.com/dypras666/azzuranext/actions/workflows/rilis.yml/badge.svg)](https://github.com/dypras666/azzuranext/actions/workflows/rilis.yml)

Pelayan untuk Next.js (`output: 'standalone'`) yang dibuat untuk STB arm64 dengan RAM kecil dan kartu microSD.

Rust melayani semua pengunjung. Node hanya dibangunkan saat ada halaman yang benar-benar harus disusun, dan ditidurkan lagi saat sepi.

## Cara kerja

Setiap permintaan dijawab dari tempat pertama yang bisa:

1. **Server lain**, untuk awalan jalur yang didaftarkan di `teruskan`.
2. **Berkas statis** dari `.next/static` dan `public`, dipadatkan sekali lalu disimpan.
3. **Redirect garis miring** bawaan Next.js.
4. **Simpanan di disk**: halaman ISR, data RSC, dan gambar hasil optimasi. Isinya sudah gzip, jadi tinggal dikirim.
5. **Node**, kalau empat di atas tidak bisa menjawab. Permintaan kembar digabung, dan bot antre di jalur terpisah.

Halaman yang basi tetap langsung dikirim, lalu disusun ulang di belakang. Kalau Node atau API gagal, salinan lama dipertahankan.

Next.js tidak lagi menulis simpanannya sendiri ke disk. `revalidateTag` dan `revalidatePath` di aplikasi tetap berfungsi.

## Pasang

Biner untuk Linux arm64 ada di [halaman rilis](https://github.com/dypras666/azzuranext/releases). Tidak butuh pustaka tambahan, cukup Node di mesin yang sama (diuji dengan Node 24).

```sh
curl -fLO https://github.com/dypras666/azzuranext/releases/latest/download/azzuranext-linux-arm64
curl -fLO https://github.com/dypras666/azzuranext/releases/latest/download/SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS
sudo install -m 755 azzuranext-linux-arm64 /usr/local/bin/azzuranext
```

Binernya butuh CPU dengan instruksi AES, SHA-2, dan CRC, seperti Cortex-A53 di STB Amlogic S905X. Raspberry Pi 4 tidak punya AES dan SHA-2, jadi di sana harus dibangun sendiri.

## Menjalankan

```sh
PORT=3000 azzuranext /folder/aplikasi
```

Foldernya adalah isi `.next/standalone` (dengan `.next/static` dan `public` sudah disalin ke sana). Node dicari di `PATH`, kecuali diatur lain.

Contoh layanan systemd:

```ini
[Service]
User=situs
WorkingDirectory=/srv/situs
Environment=PORT=3000
ExecStart=/usr/local/bin/azzuranext /srv/situs
Restart=always

[Install]
WantedBy=multi-user.target
```

## Hasil ukur

Diukur di STB Amlogic S905X (4 inti Cortex-A53, RAM 2 GB, Armbian dari microSD) dengan situs berita Next.js 16. Rekaman 521 permintaan asli diputar ulang bersamaan ke Node saja dan ke azzuranext.

| | Node saja | azzuranext |
|---|---|---|
| **Simpanan masih kosong, 10 menit** | | |
| CPU | 26% satu inti | 23% satu inti |
| RAM rata-rata | 114 MB | 88 MB |
| Tulisan ke microSD | 63 MB | 11 MB |
| Waktu tunggu pembaca (median) | 358 ms | 146 ms |
| **Simpanan sudah terisi, 5 menit (dua kali lebih padat)** | | |
| CPU | 38% satu inti | 12% satu inti |
| RAM rata-rata | 133 MB | 100 MB |
| Tulisan ke microSD | 56 MB | 3 MB |
| Waktu tunggu pembaca (median) | 157 ms | 5 ms |
| **Saat sepi, Node tidur** | | |
| RAM | 132 MB | 0,5 MB |

Kalau Node sedang tidur, halaman yang belum tersimpan butuh sekitar 5 detik karena Node harus bangun dulu.

Angka lengkap dan cara mengukurnya ada di [uji/hasil.md](uji/hasil.md).

## Setelan (`azzuranext.json`, boleh tidak ada)

| Kunci | Bawaan | Arti |
|---|---|---|
| `node` | `node` | Program Node. Boleh jalur di dalam folder aplikasi |
| `opsiNode` | `["--max-old-space-size=128", "--max-semi-space-size=2"]` | Opsi untuk Node. Naikkan angka pertama kalau halamannya berat |
| `lingkungan` | | Variabel lingkungan tambahan untuk Node |
| `sebelum` | | Modul yang dijalankan sebelum Next.js |
| `simpan` | | Halaman dinamis yang isinya hanya bergantung pada alamat, misalnya `{"/category/": 60}` (detik) |
| `teruskan` | | Awalan jalur yang diserahkan ke server lain, misalnya `{"/api/": "https://api.contoh.id"}` |
| `hilang` | | Server tujuan untuk `/_next/static/` yang tidak ada di sini |
| `tidur` | `300` | Node ditidurkan setelah sepi sekian detik |
| `tunda` | `20` | Lama menunggu halaman basi terkumpul sebelum membangunkan Node (detik) |
| `batasRam` | `256` | Node diganti yang baru kalau RAM-nya melewati ini (MB) |
| `batasDisk` | `500` | Batas simpanan (MB). Yang paling lama tidak dibuka dibuang dulu |
| `serentak`, `serentakBot` | `6`, `2` | Permintaan ke Node yang boleh jalan bersamaan |
| `segarBot` | `3600` | Bot baru memicu penyusunan ulang kalau salinannya lebih tua dari ini (detik) |
| `folderSimpanan` | `.next/cache/azzuranext` | Letak simpanan |
| `alamat` | `0.0.0.0` | Alamat yang didengarkan |

Jangan memasukkan halaman yang membaca cookie atau tajuk pengunjung ke `simpan`, karena semua orang akan melihat salinan yang sama.

## Sinyal

- `SIGHUP`: semua simpanan dianggap basi dan disusun ulang saat diminta lagi.
- `SIGUSR1`: menulis ringkasan angka ke log. Ringkasan yang sama ditulis sendiri tiap jam.

Tajuk `x-dari` di jawaban menyebut asalnya: `berkas`, `alih` (redirect garis miring), `simpanan`, `simpanan-basi`, `simpanan-darurat`, `node`, atau `asal` (server lain).

## Yang belum didukung

- Halaman di jalur yang kena middleware selalu lewat Node.
- `basePath` dan `i18n` jalan, tetapi redirect garis miringnya diserahkan ke Node.
- WebSocket tidak diteruskan.

## Membangun dan menguji

`sh bangun.sh` membuat biner arm64 dan menjalankan semua uji. Binernya dibidik ke Cortex-A53 dan memakai instruksi AES, SHA-2, dan CRC milik CPU itu. Untuk CPU lain, ubah `.cargo/config.toml`. Uji dari luar memakai Next.js tiruan di `uji/`, dijalankan GitHub di mesin arm64 setiap ada perubahan, dan bisa dijalankan juga di STB:

```sh
node uji/uji.mjs ./azzuranext
```
