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
5. **Pengecil gambar** untuk foto dari `remotePatterns` di `/_next/image`, dikerjakan di Rust tanpa Node.
6. **Node**, kalau lima di atas tidak bisa menjawab. Permintaan kembar digabung, dan bot antre di jalur terpisah.

Halaman yang basi tetap langsung dikirim, lalu disusun ulang di belakang. Kalau Node atau API gagal, salinan lama dipertahankan: halaman yang disusun selagi `fetch` ke server data gagal hanya disimpan semenit, dan baru menggantikan salinan yang bagus kalau gagalnya sudah lebih dari sejam.

Pengunjung dibedakan menurut tajuknya. Mesin pencari dan pratinjau tautan boleh mendapat salinan yang lebih tua (`segarBot`), sedangkan perayap lain seperti alat SEO, pengumpul data AI, dan skrip yang menyamar sebagai Chrome cukup dengan salinan sampai 30 hari tanpa penyusunan ulang. Peta situs, RSS, dan JSON tetap disegarkan untuk mereka kalau sudah lebih tua dari `segarBot`, dengan jatah sendiri. `curl`, pemantau situs, dan pustaka HTTP seperti okhttp di aplikasi Android juga dianggap perayap, jadi beri aplikasimu User-Agent sendiri, dan untuk memeriksa halaman dari terminal pakai `curl -A Mozilla/5.0`.

Setelah aplikasi dibangun ulang, gambar yang sudah jadi langsung dipakai lagi, kecuali gambar lokal seperti isi `public`. Halaman lama hanya diberikan ke perayap; orang dan mesin pencari selalu mendapat halaman dari build yang baru.

Next.js tidak lagi menulis simpanannya sendiri ke disk. `revalidateTag` dan `revalidatePath` di aplikasi tetap berfungsi.

### Node

Berkas Next.js tidak disentuh. Saat dimuat, modulnya diringankan di RAM:

- Bagian yang tidak dipakai saat melayani, seperti pemeriksa setelan dan alat build, tidak ikut dimuat.
- Modul yang dipakai disimpan di satu berkas bersama kode jadinya, jadi menyala lagi butuh sekitar separuh CPU.
- Langkah yang berulang saat menyusun halaman dipangkas. Isi halamannya tetap sama.

Kode Next.js hanya diganti kalau isinya persis yang dikenal (Next.js 16.5). Di versi lain bagian itu berjalan seperti aslinya, dan log menyebut tambalan mana yang tidak cocok. Penundaan modul berlaku untuk semua Next.js 16, dan beberapa fungsi bawaan yang lambat seperti `toLocaleString` diganti di semua versi. Untuk aplikasi yang memakai `cacheHandler` sendiri atau `cacheComponents`, kode dan simpanan Next.js-nya dibiarkan. `"tambal": false` mematikan semuanya.

### Gambar

Aturan `images` di `next.config` tetap berlaku: ukuran, mutu, `remotePatterns`, umur simpanan, dan penolakannya sama dengan Next.js. Kalau aturannya berubah di build baru, gambar yang sudah jadi masih dipakai sampai umurnya habis. Hasilnya WebP, atau JPEG untuk peminta yang tidak mengenal WebP. JPEG biasa dan PNG dikecilkan sambil dibaca, jadi foto besar pun hanya butuh beberapa MB RAM. JPEG bertahap harus ditampung utuh, sekitar 50 MB untuk foto 16 megapiksel, dan gambar tembus pandang yang hasilnya 4 megapiksel bisa memakai 160 MB sesaat.

- Bot yang menerima jenis gambar apa saja diberi salinan WebP yang sudah ada, atau foto aslinya kalau tidak lebih dari 512 KB.
- Gambar dari `public`, AVIF, GIF diam, PNG berjalin, PNG untuk peminta tanpa WebP, foto CMYK, dan gambar tembus pandang yang hasilnya di atas 4 megapiksel masih dikerjakan Node.
- `loader` sendiri, `unoptimized`, dan `headers()` yang mengenai `/_next/image` membuat semua gambar tetap lewat Node.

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

Rekaman 708 permintaan asli ke situs berita Next.js 16 selama 10 menit, diputar ulang bersamaan ke Node saja, azzuranext 0.1.0, dan 0.2.0 di STB Amlogic S905X (4 inti Cortex-A53, RAM 2 GB, Armbian dari microSD). Semuanya mulai dari simpanan kosong. 0.2.0 memakai `pantau`, `arsip`, umur `simpan` yang lebih panjang, dan foto unggahan yang diambil langsung dari penyimpanannya lewat `teruskan`. Waktu tunggu dihitung setelah menit pertama.

<p>
<img src="uji/grafik/cpu.svg" alt="CPU" width="410">
<img src="uji/grafik/ram.svg" alt="RAM rata-rata" width="410">
<img src="uji/grafik/tulisan.svg" alt="Tulisan ke microSD" width="410">
<img src="uji/grafik/tunggu-p95.svg" alt="Waktu tunggu pembaca, p95" width="410">
</p>

Saat diserbu perayap (1.062 permintaan dalam 10 menit, simpanan sudah terisi):

<p>
<img src="uji/grafik/badai-cpu.svg" alt="CPU" width="410">
<img src="uji/grafik/badai-ram.svg" alt="RAM rata-rata" width="410">
</p>

Kalau Node sedang tidur, halaman yang belum tersimpan butuh sekitar 2,4 detik karena Node harus bangun dulu.

Semua grafik dan tabel angkanya ada di [uji/hasil.md](uji/hasil.md).

## Setelan

Semuanya boleh tidak diisi. Letaknya di berkas `azzuranext.json` di folder aplikasi, sejajar dengan `server.js`:

```json
{
  "lingkungan": { "TZ": "Asia/Jakarta" },
  "simpan": { "/category/": 600 },
  "arsip": 86400,
  "jatahBot": 6,
  "batasDisk": 2000
}
```

| Kunci | Bawaan | Arti |
|---|---|---|
| `node` | `node` | Program Node. Boleh jalur di dalam folder aplikasi |
| `opsiNode` | `["--max-old-space-size=128", "--max-semi-space-size=2"]` | Opsi untuk Node. Naikkan angka pertama kalau halamannya berat |
| `lingkungan` | | Variabel lingkungan tambahan untuk Node. Nilainya harus teks |
| `sebelum` | | Modul yang dijalankan sebelum Next.js, misalnya `["./sebelum.mjs"]` |
| `simpan` | | Halaman dinamis yang isinya hanya bergantung pada alamat, misalnya `{"/category/": 60}` (detik, paling lama 86400) |
| `arsip` | `0` | Umur segar terpanjang untuk halaman yang alamatnya bertanggal, seperti `/2019/08/24/judul/` (detik). Umurnya 2% dari usia artikel, paling lama 30 hari. Mesin pencari boleh mendapat salinan sampai sepuluh kali umur itu. `0` berarti selalu mengikuti aplikasi |
| `pantau` | | Alamat API yang isinya berubah setiap ada berita baru. Lihat di bawah |
| `teruskan` | | Awalan jalur yang diserahkan ke server lain, misalnya `{"/api/": "https://api.contoh.id"}`. Kalau tujuannya punya folder, misalnya `{"/unggahan/": "https://s3.contoh.id/ember/"}`, berkasnya diambil dari folder itu. Bentuk berfolder ini hanya untuk berkas yang isinya tidak pernah berubah: jawabannya diberi umur setahun, sedangkan kueri dan tajuk pengunjung tidak dikirim |
| `hilang` | | Server tujuan untuk `/_next/static/` yang tidak ada di sini |
| `tidur` | `300` | Node ditidurkan setelah sepi sekian detik |
| `tunda` | `20` | Lama menunggu halaman basi terkumpul sebelum membangunkan Node (detik) |
| `batasRam` | `256` | Node diganti yang baru kalau RAM-nya melewati ini (MB) |
| `batasDisk` | `500` | Batas simpanan (MB). Yang paling lama tidak dibuka dibuang dulu. Salinan dari build sebelumnya boleh menambah separuhnya lagi. Yang lebih tua dari 30 hari dibersihkan saat ada build baru |
| `gambar` | `true` | Gambar dikecilkan di Rust. `false` berarti semuanya lewat Node |
| `tambal` | `true` | Next.js diringankan saat dimuat. `false` berarti dijalankan apa adanya |
| `serentak`, `serentakBot` | `6`, `2` | Permintaan ke Node yang boleh jalan bersamaan |
| `segarBot` | `3600` | Mesin pencari baru memicu penyusunan ulang kalau salinannya lebih tua dari ini (detik). Berlaku juga untuk peta situs, RSS, dan JSON yang diminta perayap |
| `jatahBot` | `0` | Halaman yang boleh disusun per menit untuk semua perayap. Peta situs, RSS, dan JSON punya jatah sendiri yang sama besarnya. Selebihnya mendapat salinan lama, menunggu giliran, atau dijawab 429. `0` berarti tanpa batas |
| `folderSimpanan` | `.next/cache/azzuranext` | Letak simpanan. Kalau folder aplikasi diganti utuh tiap deploy, taruh di luarnya supaya gambar yang sudah jadi tidak ikut hilang |
| `dist` | `.next` | Folder hasil build, kalau `distDir` di `next.config` diubah |
| `alamat` | `0.0.0.0` | Alamat yang didengarkan. Boleh juga lewat `AZN_ALAMAT`. Port-nya diambil dari `PORT`, bawaannya 3000 |

Jangan memasukkan halaman yang membaca cookie atau tajuk pengunjung ke `simpan`, karena semua orang akan melihat salinan yang sama.

### Memantau sumber data

Dengan `pantau`, halaman yang lewat umurnya tidak langsung disusun ulang. Alamat ini diperiksa dulu, paling sering semenit sekali dan hanya kalau ada halaman basi yang diminta. Selama jawabannya sama, halaman lama dianggap masih berlaku dan Node tidak dibangunkan.

```json
{
  "pantau": {
    "alamat": "https://api.contoh.id/berita?jumlah=20",
    "tajuk": { "x-token": "@.token" },
    "abaikan": ["jumlah_dibaca", "diubah"],
    "maks": 900
  }
}
```

- `abaikan`: kunci JSON yang sering berubah sendiri tanpa ada berita baru.
- `maks`: halaman yang lebih tua dari ini (detik) tetap disusun ulang, untuk perubahan yang tidak terlihat di alamat itu. Boleh 60 sampai 86400.
- `tajuk`: boleh kosong. Nilai berawalan `@` dibaca dari berkas di folder aplikasi, yang harus sudah ada saat dinyalakan.

Halaman yang disusun dalam 5,5 menit setelah sumbernya berubah belum dipercaya, jadi masih disusun ulang sekali lagi.

## Sinyal

- `SIGHUP`: semua simpanan dianggap basi dan disusun ulang saat diminta lagi.
- `SIGUSR1`: menulis ringkasan angka jam ini ke log. Ringkasan yang sama ditulis sendiri tiap jam.

Tajuk `x-dari` di jawaban menyebut asalnya: `berkas`, `alih` (redirect garis miring), `simpanan`, `simpanan-basi`, `simpanan-lama` (dari build sebelumnya, untuk perayap), `simpanan-darurat`, `gambar` (baru dikecilkan), `node`, atau `asal` (server lain).

## Yang belum didukung

- Halaman di jalur yang kena middleware selalu lewat Node.
- Jalur yang kena `headers()` di `next.config` juga dilayani Node, termasuk berkas statisnya. Tajuk untuk semua jalur sebaiknya dipasang di proxy depan.
- `basePath` dan `i18n` jalan, tetapi redirect garis miringnya diserahkan ke Node.
- WebSocket tidak diteruskan.

## Membangun dan menguji

`sh bangun.sh` membuat biner arm64 dan menjalankan semua uji. Binernya dibidik ke Cortex-A53 dan memakai instruksi AES, SHA-2, dan CRC milik CPU itu. Untuk CPU lain, ubah `.cargo/config.toml`. Uji dari luar memakai Next.js tiruan di `uji/`, dijalankan GitHub di mesin arm64 setiap ada perubahan, dan bisa dijalankan juga di STB:

```sh
node uji/uji.mjs ./azzuranext
```

## Lisensi

[MIT](LICENSE). Pustaka gambar yang ikut di dalam biner disebut di [LISENSI-PUSTAKA.md](LISENSI-PUSTAKA.md).
