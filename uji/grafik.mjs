// Membuat grafik untuk uji/hasil.md dan README. Ubah angkanya di bawah, lalu jalankan: node uji/grafik.mjs
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';

const FOLDER = new URL('./grafik/', import.meta.url), LEBAR = 410, TEPI = 16, KANAN = LEBAR - TEPI;
rmSync(FOLDER, { recursive: true, force: true });
mkdirSync(FOLDER);

// Satu berkas untuk tampilan terang dan gelap. Biru untuk azzuranext, abu-abu untuk pembandingnya.
const GAYA = `<style>
text{font:13px system-ui,-apple-system,"Segoe UI",sans-serif;fill:#191919}
.judul{font-size:14px;font-weight:600}.angka{font-weight:600}.besar{font-size:28px;font-weight:600}.redup{fill:#666;font-size:12px}
.alas{fill:#fff;stroke:#e7e7e7}.utama{fill:#257de0}.banding{fill:#949494}.garis{stroke:#257de0;stroke-width:2;fill:none;stroke-linejoin:round;stroke-linecap:round}
.isi{fill:#257de0;opacity:.1}.kisi{stroke:#e7e7e7}.sumbu{stroke:#c2c2c2}.acuan{stroke:#666;stroke-width:1.5;stroke-dasharray:6 4}.titik{fill:#257de0;stroke:#fff;stroke-width:2}
.puncak{font-weight:600;paint-order:stroke;stroke:#fff;stroke-width:4px;stroke-linejoin:round}
@media(prefers-color-scheme:dark){text{fill:#efefef}.redup{fill:#9c9c9c}.alas{fill:#0d1117;stroke:#303030}.utama,.isi{fill:#338ced}.banding{fill:#757575}.garis{stroke:#338ced}
.kisi{stroke:#303030}.sumbu{stroke:#474747}.acuan{stroke:#9c9c9c}.titik{fill:#338ced;stroke:#0d1117}.puncak{stroke:#0d1117}}
</style>`;
const angka = (n) => new Intl.NumberFormat('id-ID', { maximumFractionDigits: 1 }).format(n), b = (n) => Math.round(n * 10) / 10;
const teks = (x, y, isi, kelas = '', rata = '') => `<text x="${b(x)}" y="${b(y)}"${kelas && ` class="${kelas}"`}${rata && ` text-anchor="${rata}"`}>${isi}</text>`;
const kartu = (nama, judul, satuan, tinggi, isi) => writeFileSync(new URL(nama + '.svg', FOLDER), `<svg xmlns="http://www.w3.org/2000/svg" width="${LEBAR}" height="${tinggi}" viewBox="0 0 ${LEBAR} ${tinggi}" role="img">
<title>${judul}</title>${GAYA}
<rect class="alas" x=".5" y=".5" width="${LEBAR - 1}" height="${tinggi - 1}" rx="8"/>
${teks(TEPI, 28, judul, 'judul')}${satuan && teks(KANAN, 28, satuan, 'redup', 'end')}
${isi}
</svg>
`);
// Batang mendatar: siku di garis nol, ujungnya membulat.
const batang = (x, y, w, h, kelas) => { w = Math.max(w, 1.5); const r = Math.min(4, w / 2); return `<path class="${kelas}" d="M${x} ${b(y)}h${b(w - r)}a${b(r)} ${b(r)} 0 0 1 ${b(r)} ${b(r)}v${b(h - 2 * r)}a${b(r)} ${b(r)} 0 0 1 ${b(-r)} ${b(r)}h${b(r - w)}z"/>`; };

// Satu kelompok batang untuk tiap keadaan. Pembanding di `abu` baris pertama, bawaannya Node saja lawan azzuranext.
function banding(nama, judul, satuan, kelompok, siapa = ['Node saja', 'azzuranext'], x0 = 98, abu = 1) {
  const lebar = KANAN - 50 - x0, maks = Math.max(...kelompok.flatMap((k) => k.slice(1))); let y = 44, isi = '';
  for (const [ket, ...angka2] of kelompok) {
    if (ket) { isi += teks(TEPI, y + 12, ket, 'redup'); y += 20; }
    const atas = y;
    for (const [i, nilai] of angka2.entries()) {
      const kelas = i < abu ? 'banding' : 'utama', w = nilai / maks * lebar; isi += teks(TEPI, y + 14.5, siapa[i]) + batang(x0, y + 3, w, 14, kelas) + teks(x0 + Math.max(w, 1.5) + 7, y + 14.5, angka(nilai), 'angka'); y += 22;
    }
    isi += `<path class="sumbu" d="M${x0 - .5} ${atas}V${y - 2}"/>`; y += 12;
  }
  kartu(nama, judul, satuan, y + 2, isi);
}
// Satu ukuran untuk beberapa baris.
function deretan(nama, judul, satuan, baris) {
  const lebar = KANAN - 44 - TEPI, maks = Math.max(...baris.map((x) => x[1])); let y = 42, isi = '';
  for (const [ket, nilai, kelas = 'utama'] of baris) { const w = nilai / maks * lebar; isi += teks(TEPI, y + 12, ket, kelas === 'utama' ? '' : 'redup') + batang(TEPI, y + 18, w, 10, kelas) + teks(TEPI + w + 7, y + 27.5, angka(nilai), 'angka'); y += 38; }
  kartu(nama, judul, satuan, y + 4, isi);
}
// Angka per menit di situs hidup. Tiap rekaman punya sumbu waktunya sendiri, garis putus-putus adalah Node saja sebelum diganti.
function perjalanan(nama, judul, satuan, rekaman, tik, [acuan, ketAcuan]) {
  const x0 = 46, x1 = KANAN - 30, y0 = 184, y1 = 74, SELA = 30, maks = tik.at(-1), semua = rekaman.flat(), puncak = semua.reduce((a, c) => c[1] > a[1] ? c : a), akhir = semua.at(-1);
  const skala = (x1 - x0 - SELA * (rekaman.length - 1)) / rekaman.reduce((n, r) => n + r.length - 1, 0), Y = (v) => b(y0 - v / maks * (y0 - y1)), letak = new Map(); let x = x0;
  let isi = `<path class="garis" d="M${TEPI} 46h16"/>` + teks(TEPI + 22, 50, 'azzuranext', 'redup') + `<path class="acuan" d="M${TEPI + 100} 46h16"/>` + teks(TEPI + 122, 50, ketAcuan, 'redup') + tik.map((v) => teks(x0 - 8, Y(v) + 4, angka(v), 'redup', 'end')).join('');
  for (const r of rekaman) {
    const kiri = x; for (const [i, c] of r.entries()) letak.set(c, b(kiri + i * skala)); x = kiri + (r.length - 1) * skala;
    const l = r.map((c) => `${letak.get(c)} ${Y(c[1])}`).join('L');
    isi += tik.map((v) => `<path class="${v ? 'kisi' : 'sumbu'}" d="M${b(kiri)} ${Math.round(Y(v)) + .5}H${b(x)}"/>`).join('') + `<path class="isi" d="M${l}L${b(x)} ${y0}L${b(kiri)} ${y0}z"/>`
      + `<path class="acuan" d="M${b(kiri)} ${Y(acuan)}H${b(x)}"/><path class="garis" d="M${l}"/>` + teks(kiri, y0 + 18, r[0][0], 'redup') + teks(x, y0 + 18, r.at(-1)[0], 'redup', 'end');
    x += SELA;
  }
  if (puncak !== akhir) isi += teks(letak.get(puncak), Y(puncak[1]) - 8, angka(puncak[1]), 'puncak', 'middle');
  isi += `<circle class="titik" cx="${letak.get(akhir)}" cy="${Y(akhir[1])}" r="5"/>` + teks(letak.get(akhir) + 11, Y(akhir[1]) + 4.5, angka(akhir[1]), 'angka');
  kartu(nama, judul, satuan, 216, isi);
}
// Angka tunggal, dua kolom. Baris kecil kedua adalah angka Node saja.
function ubin(nama, judul, isi) {
  kartu(nama, judul, '', 198, isi.map(([nilai, ket, node], i) => { const x = TEPI + (i % 2) * 192, y = 72 + (i >> 1) * 74; return teks(x, y, nilai, 'besar') + teks(x, y + 19, ket, 'redup') + (node ? teks(x, y + 35, 'Node saja ' + node, 'redup') : ''); }).join(''));
}

const TIGA = ['Node saja', '0.1.0', '0.2.0'], tiga = (nama, judul, satuan, nilai) => banding(nama, judul, satuan, [['', ...nilai]], TIGA, 98, 2);
// 10 menit lalu lintas biasa, 708 permintaan asli, semuanya mulai dari simpanan kosong.
tiga('cpu', 'CPU', '% dari satu inti', [44.2, 37.2, 23.3]);
tiga('ram', 'RAM rata-rata', 'MB', [117, 91, 66]);
tiga('ram-puncak', 'RAM puncak', 'MB', [141, 111, 80]);
tiga('tulisan', 'Tulisan ke microSD', 'MB', [91, 16.2, 16.6]);
tiga('tunggu', 'Waktu tunggu pembaca, median', 'ms', [1511, 48, 59]);
tiga('tunggu-p95', 'Waktu tunggu pembaca, p95', 'ms', [7076, 4349, 1739]);

// 10 menit saat diserbu perayap, 1.062 permintaan asli, simpanan sudah terisi.
const badai = (nama, judul, satuan, nilai) => banding('badai-' + nama, judul, satuan, [['', ...nilai]], ['0.1.0', '0.2.0', '0.2.0, jatahBot 6'], 128);
badai('cpu', 'CPU', '% dari satu inti', [44.5, 25.5, 9.6]);
badai('ram', 'RAM rata-rata', 'MB', [84, 60, 60]);
badai('ram-puncak', 'RAM puncak', 'MB', [133, 85, 67]);
badai('tulisan', 'Tulisan ke microSD', 'MB', [23.1, 17.6, 8.7]);
badai('susun', 'Dijawab dengan menyusun di Node', 'permintaan', [575, 371, 95]);
badai('tunggu', 'Waktu tunggu perayap, p95', 'ms', [22565, 1030, 12894]);

// Satu per satu, tanpa simpanan.
const dua = (nama, judul, satuan, nilai, siapa = ['0.1.0', '0.2.0']) => banding(nama, judul, satuan, [['', ...nilai]], siapa);
dua('artikel-cpu', 'CPU per artikel baru', 'ms', [444, 339]);
dua('artikel-tunggu', 'Waktu tunggu artikel baru, median', 'ms', [413, 296]);
dua('menyala-cpu', 'CPU menyalakan Node sampai artikel pertama', 'detik', [7.6, 4.1]);
dua('menyala-lama', 'Lama menyala sampai artikel pertama', 'detik', [5.8, 2.6]);
banding('gambar-cpu', 'CPU per gambar', 'ms', [['WebP selebar 640', 437, 64], ['WebP selebar 1600', 821, 105]], ['Next.js', '0.2.0']);

// 800 permintaan ke halaman yang itu-itu saja, 8 bersamaan.
banding('sering-lama', 'Lama melayani 800 permintaan', 'detik', [['', 61.3, 1.6]]);

// Situs hidup, satu angka per menit sesudah pelayannya diganti.
const rekaman = (awal, isi) => isi.map((v, i) => { const [j, m] = awal; const t = j * 60 + m + i; return [`${String(t / 60 | 0).padStart(2, '0')}:${String(t % 60).padStart(2, '0')}`, v]; });
perjalanan('hidup-cpu', 'CPU per menit', '% dari satu inti', [rekaman([22, 42], [16, 9, 14, 18, 10, 22, 56, 27, 23, 13]), rekaman([23, 4], [19, 15, 14, 11, 12, 18, 16, 40])], [0, 20, 40, 60], [23.9, 'Node saja, rata-rata 23,9']);
perjalanan('hidup-ram', 'RAM per menit', 'MB', [rekaman([22, 42], [84, 84, 85, 89, 87, 93, 99, 100, 91, 93]), rekaman([23, 4], [99, 98, 98, 99, 98, 102, 94, 103])], [0, 50, 100, 150, 200], [164, 'Node saja, terakhir 164']);
deretan('hidup-asal', 'Dijawab dari mana', '% permintaan', [['Simpanan', 48], ['Disusun Node saat diminta', 37], ['Berkas statis dan redirect', 10], ['Server API', 2]]);
ubin('hidup', '32 menit sejak diganti ke 0.1.0', [['19,5%', 'CPU rata-rata', '23,9%'], ['7,8 MB', 'ditulis per 10 menit', '60,8 MB'], ['0 / 2.196', 'permintaan gagal'], ['99%', 'waktu Node terjaga']]);

// Setelan Node. Tanda + berarti ditambahkan ke setelan di atasnya.
const setelan = (nilai) => ['Heap 160 MB, arena 2', '+ arena 1, ambang trim 128 KB, libvips satu utas', '+ heap 96 MB, semi-space 2 MB (dipakai)', '+ optimize-for-size', 'Heap 80 MB, semi-space 4 MB, GC satu utas'].map((ket, i) => [ket, nilai[i], i === 2 ? 'utama' : 'banding']);
deretan('setelan-ram', 'RAM menurut setelan', 'MB', setelan([159, 90, 77, 72, 109]));
deretan('setelan-cpu', 'CPU total menurut setelan', 'detik', setelan([55, 60, 59, 67, 59]));

ubin('lulus', 'Yang lulus', [['49 / 49', 'uji unit'], ['95 / 95', 'uji dari luar, di STB'], ['1.922 / 1.924', 'jawaban sama persis'], ['1.770 / 1.770', 'permintaan diputar ulang']]);
ubin('menyala', 'Menyala, tidur, dan bangun', [['0,7 detik', 'siap melayani'], ['0,5 MB', 'RAM saat Node tidur', '132 MB saat sepi'], ['2,4 detik', 'halaman baru saat Node tidur'], ['6,5 MB', 'paket kode jadi per build']]);
