# Hasil uji azzuranext 0.1.0

Diukur 24 Desember 2026 di perangkat yang sama untuk semua angka di bawah.

| | |
|---|---|
| Perangkat | STB Fiberhome HG680P, Amlogic S905X, 4 inti Cortex-A53, RAM 2 GB |
| Sistem | Armbian (Debian 13), berjalan dari microSD |
| Aplikasi | Portal berita, Next.js 16.5.3 `standalone`, Node 24.24 |
| Node saja | `--max-old-space-size=160`, `MALLOC_ARENA_MAX=2`, simpanan halaman di RAM dimatikan |
| azzuranext | Node dengan `--max-old-space-size=96 --max-semi-space-size=2`, halaman kategori dan tag ikut disimpan |

RAM adalah memori anonim seluruh proses di layanan itu (Rust dan Node). CPU dalam persen dari satu inti, jadi 100% berarti seperempat kemampuan STB.

## Uji kebenaran

- 20 uji unit dan 40 uji dari luar lulus di STB, diulang empat kali berturut-turut. Di Windows 37 uji dari luar, karena tiga sisanya memakai sinyal Linux. Uji yang sama dijalankan GitHub di mesin arm64 setiap ada perubahan.
- 45 alamat dibandingkan dengan Node saja: kode statusnya sama semua. 24 jawaban sama persis per byte, 21 lainnya hanya berbeda urutan tag, penanda susunan, atau cap waktu.
- 24 permintaan RSC dari browser sungguhan semuanya diterima dan tersimpan.

## Trafik asli yang diputar ulang

521 permintaan dari rekaman 10 menit, dikirim ke dua pelayan bersamaan dengan jeda aslinya. Sekitar sepertiganya dari bot, dan 381 di antaranya unik.

**Simpanan masih kosong, kecepatan asli (594 detik)**

| | Node saja | azzuranext |
|---|---|---|
| CPU | 26,1% | 22,9% |
| RAM rata-rata / puncak | 114 / 130 MB | 88 / 103 MB |
| Tulisan ke microSD | 63,3 MB | 11,4 MB |
| Waktu tunggu, semua: median / p95 | 525 / 3.054 ms | 354 / 2.136 ms |
| Waktu tunggu, pembaca: median / p95 | 358 / 3.169 ms | 146 / 2.148 ms |
| Gagal | 0 | 0 |

**Simpanan sudah terisi, dua kali lebih cepat (297 detik)**

| | Node saja | azzuranext |
|---|---|---|
| CPU | 38,3% | 11,6% |
| RAM rata-rata / puncak | 133 / 145 MB | 100 / 104 MB |
| Tulisan ke microSD | 55,5 MB | 3,0 MB |
| Waktu tunggu, semua: median / p95 | 128 / 2.009 ms | 4 / 18 ms |
| Waktu tunggu, pembaca: median / p95 | 157 / 2.492 ms | 5 / 21 ms |
| Gagal | 0 | 0 |

Selisihnya kecil di tabel pertama karena 342 dari 521 permintaan memang harus disusun Node dulu. Di tabel kedua tinggal 10.

## Halaman yang sering dibuka

800 permintaan ke 5 halaman yang sama, 8 bersamaan.

| | Node saja | azzuranext |
|---|---|---|
| Lama | 61,3 detik | 1,6 detik |
| CPU per permintaan | 121 ms | 1 ms |
| Waktu tunggu: median / p95 | 513 / 1.374 ms | 15 / 30 ms |

Menyusun satu artikel baru tetap sekitar 400 ms CPU, karena itu pekerjaan Node.

## Dipasang di situs hidup

Situs yang sama, trafik asli, malam yang sama. Trafiknya tidak persis sama di kedua waktu, jadi ini gambaran saja.

| | Node saja (107 menit) | azzuranext (10 menit pertama) |
|---|---|---|
| CPU rata-rata | 24% | 21% |
| RAM | 164 MB sesaat sebelum diganti | rata-rata 90 MB, puncak 117 MB |
| Tulisan ke microSD tiap 10 menit | 60 MB | 10 MB |
| Gagal | tidak dicatat | 0 dari 470 permintaan |

CPU baru turun sedikit karena simpanannya masih hampir kosong: 325 dari 470 permintaan itu halaman yang harus disusun dulu. Bandingkan dengan tabel "simpanan sudah terisi" di atas.

## Setelan RAM untuk Node

Beban sama: 81 alamat campuran lalu 20 sampai 25 artikel baru. Baris pertama diukur sendirian, sisanya berpasangan.

| Setelan | RAM di akhir | CPU total |
|---|---|---|
| Heap 160 MB, `MALLOC_ARENA_MAX=2` | 159 MB | 55 detik |
| Ditambah `MALLOC_ARENA_MAX=1`, ambang trim dan mmap 128 KB, `VIPS_CONCURRENCY=1` | 90 MB | 60 detik |
| Ditambah heap 96 MB dan semi-space 2 MB | 77 MB | 59 detik |
| Ditambah `--optimize-for-size` | 72 MB | 67 detik |
| Heap 80 MB, semi-space 4 MB, `--single-threaded-gc` | 109 MB | 59 detik |

Baris ketiga yang dipakai. Baris keempat hemat 5 MB lagi, tetapi CPU-nya naik sekitar 14%.

## Menyala, tidur, dan bangun

| | |
|---|---|
| Siap melayani sejak dinyalakan | 0,7 detik |
| RAM sebelum Node dibutuhkan | 0,3 MB |
| RAM saat Node tidur | 0,5 MB, CPU mendekati nol |
| Node bangun | sekitar 2 detik |
| Halaman yang belum tersimpan saat Node tidur | 5 sampai 8 detik |
