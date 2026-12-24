// Menulis teks lisensi semua pustaka yang ikut di dalam biner, karena lisensinya meminta teksnya disertakan.
import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';

const sasaran = 'aarch64-unknown-linux-musl', berkasLisensi = /^(licen[cs]e|copying|notice|copyright|unlicense)/i;
const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', sasaran], { maxBuffer: 1 << 26 }));
const teks = new Map(); // teks yang sama persis ditulis sekali, dengan daftar pemakainya
for (const p of meta.packages.filter((p) => p.source)) {
  const folder = dirname(p.manifest_path), ada = readdirSync(folder).filter((b) => berkasLisensi.test(b));
  if (!ada.length) throw new Error(`${p.name} tidak membawa berkas lisensi`);
  for (const b of ada) {
    const isi = readFileSync(join(folder, b), 'utf8').replaceAll('\r', '').trim();
    teks.set(isi, [...(teks.get(isi) ?? []), `${p.name} ${p.version} (${p.license})`]);
  }
}
console.log(`Biner azzuranext memuat pustaka berikut, masing-masing dengan lisensinya sendiri.

Pustaka standar Rust (MIT OR Apache-2.0), Copyright (c) The Rust Project Contributors
musl libc (MIT), Copyright (c) 2005-2020 Rich Felker, et al.
Teks MIT dan Apache-2.0 ada di bawah.`);
for (const [isi, pemakai] of teks) console.log(`\n${'='.repeat(78)}\n${[...new Set(pemakai)].join('\n')}\n${'-'.repeat(78)}\n${isi}`);
