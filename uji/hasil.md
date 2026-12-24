# Hasil uji azzuranext 0.1.0

HG680P (Amlogic S905X, RAM 2 GB) · Armbian di microSD · Next.js 16.5.3 · Node 24.24 · 24 Desember 2026

## Trafik asli yang diputar ulang

<p>
<img src="grafik/cpu.svg" alt="CPU" width="410">
<img src="grafik/ram.svg" alt="RAM rata-rata" width="410">
<img src="grafik/tulisan.svg" alt="Tulisan ke microSD" width="410">
<img src="grafik/tunggu.svg" alt="Waktu tunggu pembaca, median" width="410">
<img src="grafik/ram-puncak.svg" alt="RAM puncak" width="410">
<img src="grafik/tunggu-p95.svg" alt="Waktu tunggu pembaca, p95" width="410">
</p>

<details>
<summary>Tabel angka</summary>

| | Node saja | azzuranext | Node saja | azzuranext |
|---|---|---|---|---|
| **Simpanan** | **kosong** | **kosong** | **terisi** | **terisi** |
| Permintaan | 521 | 521 | 521 | 521 |
| Lama (detik) | 594 | 594 | 297 | 297 |
| CPU (%) | 26,1 | 22,9 | 38,3 | 11,6 |
| RAM rata-rata (MB) | 114 | 88 | 133 | 100 |
| RAM puncak (MB) | 130 | 103 | 145 | 104 |
| Tulisan ke microSD (MB) | 63,3 | 11,4 | 55,5 | 3,0 |
| Tunggu semua, median (ms) | 525 | 354 | 128 | 4 |
| Tunggu semua, p95 (ms) | 3.054 | 2.136 | 2.009 | 18 |
| Tunggu pembaca, median (ms) | 358 | 146 | 157 | 5 |
| Tunggu pembaca, p95 (ms) | 3.169 | 2.148 | 2.492 | 21 |
| Gagal | 0 | 0 | 0 | 0 |

</details>

## Halaman yang sering dibuka

<p>
<img src="grafik/sering-lama.svg" alt="Lama melayani 800 permintaan" width="410">
<img src="grafik/sering-cpu.svg" alt="CPU per permintaan" width="410">
<img src="grafik/sering-tunggu.svg" alt="Waktu tunggu, median" width="410">
<img src="grafik/baru-cpu.svg" alt="CPU per artikel baru" width="410">
</p>

<details>
<summary>Tabel angka</summary>

| 800 permintaan, 8 bersamaan | Node saja | azzuranext |
|---|---|---|
| Lama (detik) | 61,3 | 1,6 |
| CPU per permintaan (ms) | 121 | 1 |
| Tunggu, median (ms) | 513 | 15 |
| Tunggu, p95 (ms) | 1.374 | 30 |
| CPU per artikel baru (ms) | 400 | 400 |

</details>

## Situs hidup

<p>
<img src="grafik/hidup-cpu.svg" alt="CPU per menit" width="410">
<img src="grafik/hidup-ram.svg" alt="RAM per menit" width="410">
<img src="grafik/hidup-asal.svg" alt="Dijawab dari mana" width="410">
<img src="grafik/hidup.svg" alt="32 menit sejak diganti" width="410">
</p>

<details>
<summary>Tabel angka</summary>

| | Node saja | azzuranext, 10 menit pertama | azzuranext, 32 menit |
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
| Unit | GitHub arm64 | 20 / 20 |
| Unit | Windows | 20 / 20 |
| Dari luar | STB, 4 putaran | 40 / 40 |
| Dari luar | GitHub arm64 | 40 / 40 |
| Dari luar | Windows | 37 / 37 |
| Permintaan RSC dari browser | STB | 24 / 24 |

| Dibandingkan dengan Node saja | Alamat |
|---|---|
| Kode status sama | 45 / 45 |
| Isi sama persis | 24 |
| Beda urutan tag, penanda susunan, atau cap waktu | 21 |
| Beda lainnya | 0 |

| | Node saja | azzuranext |
|---|---|---|
| Siap melayani (detik) | – | 0,7 |
| RAM sebelum Node dibutuhkan (MB) | – | 0,3 |
| RAM saat sepi, Node tidur (MB) | 132 | 0,5 |
| Node bangun (detik) | – | 2 |
| Halaman belum tersimpan saat Node tidur (detik) | – | 5–8 |

</details>

## Perangkat dan setelan

<details>
<summary>Tabel perangkat</summary>

| | |
|---|---|
| Tanggal | 24 Desember 2026 |
| Perangkat | Fiberhome HG680P, Amlogic S905X, 4× Cortex-A53, RAM 2 GB |
| Sistem | Armbian (Debian 13), microSD |
| Aplikasi | Portal berita, Next.js 16.5.3 `standalone`, Node 24.24 |
| Node saja | `--max-old-space-size=160`, `MALLOC_ARENA_MAX=2` |
| azzuranext | Node `--max-old-space-size=96 --max-semi-space-size=2` |
| CPU | % dari satu inti |
| RAM | Memori anonim, Rust + Node |

</details>
