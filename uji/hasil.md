# Hasil uji azzuranext

HG680P (Amlogic S905X, RAM 2 GB) · Armbian di microSD · Next.js 16.5.3 · Node 24.24 · 24 dan 25 Desember 2026

## Trafik biasa, mulai dari simpanan kosong

<p>
<img src="grafik/cpu.svg" alt="CPU" width="410">
<img src="grafik/ram.svg" alt="RAM rata-rata" width="410">
<img src="grafik/tulisan.svg" alt="Tulisan ke microSD" width="410">
<img src="grafik/tunggu-p95.svg" alt="Waktu tunggu pembaca, p95" width="410">
<img src="grafik/ram-puncak.svg" alt="RAM puncak" width="410">
<img src="grafik/tunggu.svg" alt="Waktu tunggu pembaca, median" width="410">
</p>

<details>
<summary>Tabel angka</summary>

| 708 permintaan asli, 10 menit | Node saja | 0.1.0 | 0.2.0 |
|---|---|---|---|
| CPU (% dari satu inti) | 44,2 | 37,2 | 23,3 |
| RAM rata-rata (MB) | 117 | 91 | 66 |
| RAM p95 (MB) | 137 | 101 | 72 |
| RAM puncak (MB) | 141 | 111 | 80 |
| Tulisan ke microSD (MB) | 91 | 16,2 | 16,6 |
| Halaman yang disusun Node | – | 551 | 333 |
| Tunggu pembaca, median (ms) | 1.511 | 48 | 59 |
| Tunggu pembaca, p95 (ms) | 7.076 | 4.349 | 1.739 |
| Tunggu mesin pencari, p95 (ms) | 2.203 | 1.302 | 971 |
| Tunggu perayap, p95 (ms) | 6.832 | 4.980 | 1.673 |
| Gagal | 0 | 0 | 0 |

Semua pelayan menerima permintaan yang sama pada saat yang sama. Waktu tunggu dihitung setelah menit pertama, karena di awal semuanya menyala bersamaan.

</details>

## Diserbu perayap

<p>
<img src="grafik/badai-cpu.svg" alt="CPU" width="410">
<img src="grafik/badai-ram.svg" alt="RAM rata-rata" width="410">
<img src="grafik/badai-ram-puncak.svg" alt="RAM puncak" width="410">
<img src="grafik/badai-tulisan.svg" alt="Tulisan ke microSD" width="410">
<img src="grafik/badai-susun.svg" alt="Dijawab dengan menyusun di Node" width="410">
<img src="grafik/badai-tunggu.svg" alt="Waktu tunggu perayap, p95" width="410">
</p>

<details>
<summary>Tabel angka</summary>

| 1.062 permintaan asli, 10 menit, simpanan terisi | 0.1.0 | 0.2.0 | 0.2.0, `jatahBot` 6 |
|---|---|---|---|
| CPU (% dari satu inti) | 44,5 | 25,5 | 9,6 |
| RAM rata-rata (MB) | 84 | 60 | 60 |
| RAM p95 (MB) | 113 | 73 | 66 |
| RAM puncak (MB) | 133 | 85 | 67 |
| Tulisan ke microSD (MB) | 23,1 | 17,6 | 8,7 |
| Dijawab dengan menyusun di Node | 575 | 371 | 95 |
| Perayap yang diminta kembali nanti (429) | 0 | 0 | 282 |
| Tunggu pembaca, median (ms) | 21 | 21 | 20 |
| Tunggu pembaca, p95 (ms) | 701 | 512 | 663 |
| Tunggu mesin pencari, p95 (ms) | 1.148 | 832 | 699 |
| Tunggu perayap, p95 (ms) | 22.565 | 1.030 | 12.894 |

| CPU per menit (%) | 0.1.0 | 0.2.0 | 0.2.0, `jatahBot` 6 |
|---|---|---|---|
| 1 | 26 | 20 | 20 |
| 2 | 11 | 6 | 5 |
| 3 | 18 | 16 | 13 |
| 4 | 11 | 6 | 7 |
| 5 | 30 | 20 | 17 |
| 6 | 11 | 6 | 5 |
| 7 | 21 | 15 | 8 |
| 8 | 72 | 61 | 7 |
| 9 | 75 | 64 | 6 |
| 10 | 136 | 48 | 9 |

</details>

## Satu halaman dan satu gambar

<p>
<img src="grafik/artikel-cpu.svg" alt="CPU per artikel baru" width="410">
<img src="grafik/artikel-tunggu.svg" alt="Waktu tunggu artikel baru, median" width="410">
<img src="grafik/menyala-cpu.svg" alt="CPU menyalakan Node sampai artikel pertama" width="410">
<img src="grafik/menyala-lama.svg" alt="Lama menyala sampai artikel pertama" width="410">
<img src="grafik/gambar-cpu.svg" alt="CPU per gambar" width="410">
<img src="grafik/sering-lama.svg" alt="Lama melayani 800 permintaan" width="410">
</p>

<details>
<summary>Tabel angka</summary>

| Artikel yang belum tersimpan | 0.1.0 | 0.2.0 |
|---|---|---|
| CPU per artikel, rata-rata (ms) | 444 | 339 |
| CPU per artikel, median (ms) | 368 | 288 |
| Tunggu, median (ms) | 413 | 296 |
| RAM sesudah 60 halaman (MB) | 76 | 57 |
| RAM 12 detik kemudian (MB) | 63 | 45 |

| Node dinyalakan sampai artikel pertama | 0.1.0 | 0.2.0 |
|---|---|---|
| CPU (detik) | 7,6 | 4,1 |
| CPU, pertama kali setelah build (detik) | 7,7 | 6,4 |
| Lama (detik) | 5,8 | 2,6 |
| Paket kode jadi, ditulis sekali per build (MB) | – | 6,5 |

| 30 foto asli dikecilkan | Next.js | 0.2.0 |
|---|---|---|
| WebP selebar 640, CPU (ms) | 437 | 64 |
| WebP selebar 1600, CPU (ms) | 821 | 105 |

| Halaman yang itu-itu saja, 800 permintaan, 8 bersamaan | Node saja | 0.1.0 |
|---|---|---|
| Lama (detik) | 61,3 | 1,6 |
| CPU per permintaan (ms) | 121 | 1 |
| Tunggu, median (ms) | 513 | 15 |
| Tunggu, p95 (ms) | 1.374 | 30 |

</details>

## Situs hidup dengan 0.1.0

<p>
<img src="grafik/hidup-cpu.svg" alt="CPU per menit" width="410">
<img src="grafik/hidup-ram.svg" alt="RAM per menit" width="410">
<img src="grafik/hidup-asal.svg" alt="Dijawab dari mana" width="410">
<img src="grafik/hidup.svg" alt="32 menit sejak diganti" width="410">
</p>

<details>
<summary>Tabel angka</summary>

| | Node saja | 0.1.0, 10 menit pertama | 0.1.0, 32 menit |
|---|---|---|---|
| Jam | 20:52–22:39 | 22:41–22:51 | 22:39–23:11 |
| Lama pengukuran (menit) | 107 | 10 | 32 |
| CPU (%) | 23,9 | 21,3 | 19,5 |
| RAM di akhir (MB) | 164 | 93 | 103 |
| Tulisan ke microSD per 10 menit (MB) | 60,8 | 10 | 7,8 |
| RAM puncak (MB) | – | 117 | – |
| Permintaan | – | 470 | 2.196 |
| Halaman yang disusun Node | – | 325 | 1.043 |
| Gagal | – | 0 | 0 |
| Waktu Node terjaga (%) | – | – | 99 |

| Dijawab dari mana, 32 menit | % permintaan |
|---|---|
| Simpanan yang masih segar | 25 |
| Simpanan basi, disegarkan di belakang | 23 |
| Disusun Node saat diminta | 37 |
| Berkas statis | 5 |
| Redirect | 5 |
| Server API | 2 |

| Jam | CPU (%) | RAM (MB) |
|---|---|---|
| 22:42 | 16 | 84 |
| 22:43 | 9 | 84 |
| 22:44 | 14 | 85 |
| 22:45 | 18 | 89 |
| 22:46 | 10 | 87 |
| 22:47 | 22 | 93 |
| 22:48 | 56 | 99 |
| 22:49 | 27 | 100 |
| 22:50 | 23 | 91 |
| 22:51 | 13 | 93 |
| 23:04 | 19 | 99 |
| 23:05 | 15 | 98 |
| 23:06 | 14 | 98 |
| 23:07 | 11 | 99 |
| 23:08 | 12 | 98 |
| 23:09 | 18 | 102 |
| 23:10 | 16 | 94 |
| 23:11 | 40 | 103 |

</details>

## Setelan RAM untuk Node

<p>
<img src="grafik/setelan-ram.svg" alt="RAM menurut setelan" width="410">
<img src="grafik/setelan-cpu.svg" alt="CPU total menurut setelan" width="410">
</p>

<details>
<summary>Tabel angka</summary>

| Setelan | RAM (MB) | CPU total (detik) | Dipakai |
|---|---|---|---|
| Heap 160 MB, `MALLOC_ARENA_MAX=2` | 159 | 55 | |
| + `MALLOC_ARENA_MAX=1`, ambang trim dan mmap 128 KB, `VIPS_CONCURRENCY=1` | 90 | 60 | |
| + heap 96 MB, semi-space 2 MB | 77 | 59 | ✓ |
| + `--optimize-for-size` | 72 | 67 | |
| Heap 80 MB, semi-space 4 MB, `--single-threaded-gc` | 109 | 59 | |

| Batas heap di 0.2.0, trafik biasa | RAM rata-rata (MB) | RAM puncak (MB) | CPU (% dari satu inti) |
|---|---|---|---|
| 96 MB | 66 | 80 | 23,3 |
| 64 MB | 66 | 73 | 23,5 |

</details>

## Uji kebenaran

<p>
<img src="grafik/lulus.svg" alt="Yang lulus" width="410">
<img src="grafik/menyala.svg" alt="Menyala, tidur, dan bangun" width="410">
</p>

<details>
<summary>Tabel angka</summary>

| Uji | Tempat | Lulus |
|---|---|---|
| Unit | Windows | 48 / 48 |
| Dari luar | STB | 95 / 95 |
| Dari luar | Windows | 91 / 91 |
| Permintaan yang diputar ulang | STB | 1.770 / 1.770 |

| Dibandingkan dengan Next.js asli | Jumlah |
|---|---|
| Jawaban yang sama persis | 1.922 / 1.924 |
| Beda urutan baris RSC | 2 |
| Beda isi | 0 |
| Permintaan gambar yang diputuskan sama | 786 / 786 |

| | Node saja | 0.2.0 |
|---|---|---|
| Siap melayani (detik) | – | 0,7 |
| RAM saat sepi, Node tidur (MB) | 132 | 0,5 |
| Halaman belum tersimpan saat Node tidur (detik) | – | 2,4 |

</details>

## Perangkat dan setelan

<details>
<summary>Tabel perangkat</summary>

| | |
|---|---|
| Tanggal | 24 dan 25 Desember 2026 |
| Perangkat | Fiberhome HG680P, Amlogic S905X, 4× Cortex-A53, RAM 2 GB |
| Sistem | Armbian (Debian 13), microSD |
| Aplikasi | Portal berita, Next.js 16.5.3 `standalone`, Node 24.24 |
| Node saja | `--max-old-space-size=160`, `MALLOC_ARENA_MAX=2` |
| azzuranext | Node `--max-old-space-size=96 --max-semi-space-size=2` |
| Setelan tambahan untuk 0.2.0 | `arsip` 1 hari, `pantau` ke API berita, `simpan` `/tag/` 10 menit dan `/halaman/` 1 jam, foto unggahan diambil langsung dari penyimpanannya |
| CPU | % dari satu inti |
| RAM | Memori anonim, Rust + Node |

</details>
