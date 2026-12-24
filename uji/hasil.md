# Hasil uji azzuranext 0.1.0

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

## Uji kebenaran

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

## Trafik asli yang diputar ulang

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

## Halaman yang sering dibuka

| 800 permintaan, 8 bersamaan | Node saja | azzuranext |
|---|---|---|
| Lama (detik) | 61,3 | 1,6 |
| CPU per permintaan (ms) | 121 | 1 |
| Tunggu, median (ms) | 513 | 15 |
| Tunggu, p95 (ms) | 1.374 | 30 |
| CPU per artikel baru (ms) | 400 | 400 |

## Situs hidup

| | Node saja | azzuranext, baru dinyalakan |
|---|---|---|
| Lama pengukuran (menit) | 107 | 10 |
| CPU (%) | 23,9 | 21,3 |
| RAM di akhir (MB) | 164 | 93 |
| RAM puncak (MB) | – | 117 |
| Tulisan ke microSD per 10 menit (MB) | 60 | 10 |
| Permintaan | – | 470 |
| Halaman yang harus disusun | – | 325 |
| Gagal | – | 0 |

## Setelan RAM untuk Node

| Setelan | RAM (MB) | CPU total (detik) | Dipakai |
|---|---|---|---|
| Heap 160 MB, `MALLOC_ARENA_MAX=2` | 159 | 55 | |
| + `MALLOC_ARENA_MAX=1`, ambang trim dan mmap 128 KB, `VIPS_CONCURRENCY=1` | 90 | 60 | |
| + heap 96 MB, semi-space 2 MB | 77 | 59 | ✓ |
| + `--optimize-for-size` | 72 | 67 | |
| Heap 80 MB, semi-space 4 MB, `--single-threaded-gc` | 109 | 59 | |

## Menyala, tidur, dan bangun

| | |
|---|---|
| Siap melayani (detik) | 0,7 |
| RAM sebelum Node dibutuhkan (MB) | 0,3 |
| RAM saat Node tidur (MB) | 0,5 |
| Node bangun (detik) | 2 |
| Halaman belum tersimpan saat Node tidur (detik) | 5–8 |
