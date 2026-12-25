// Menulis teks lisensi semua pustaka yang ikut di dalam biner, karena lisensinya meminta teksnya disertakan.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';

const sasaran = 'aarch64-unknown-linux-musl', berkasLisensi = /^(licen[cs]e|copying|notice|copyright|unlicense|patents)/i;
const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', sasaran], { maxBuffer: 1 << 26 }));
const teks = new Map(); // teks yang sama persis ditulis sekali, dengan daftar pemakainya
const tanpaTeks = []; // pustaka yang hanya menyebut nama lisensinya
for (const p of meta.packages.filter((p) => p.source)) {
  const folder = dirname(p.manifest_path), bawaan = join(folder, 'vendor');
  const ada = readdirSync(folder).filter((b) => berkasLisensi.test(b));
  // kode C yang dibawa sebuah pustaka punya lisensinya sendiri
  const kodeC = existsSync(bawaan) ? readdirSync(bawaan).filter((b) => berkasLisensi.test(b)) : [];
  if (!ada.length && (p.license !== 'MIT' || !kodeC.length)) throw new Error(`${p.name} tidak membawa berkas lisensi`);
  if (!ada.length) tanpaTeks.push(`${p.name} (${p.license}), Copyright (c) ${p.authors.map((a) => a.replace(/ *<.*>/, '')).join(', ')}`);
  const catat = (berkas, nama) => {
    const isi = readFileSync(berkas, 'utf8').replaceAll('\r', '').trim();
    teks.set(isi, [...(teks.get(isi) ?? []), nama]);
  };
  for (const b of ada) catat(join(folder, b), `${p.name} ${p.version} (${p.license})`);
  for (const b of kodeC) catat(join(bawaan, b), `Kode C di dalam ${p.name} ${p.version}`);
}
console.log(`Biner azzuranext memuat pustaka berikut, masing-masing dengan lisensinya sendiri.

Pustaka standar Rust (MIT OR Apache-2.0), Copyright (c) The Rust Project Contributors
musl libc (MIT), Copyright (c) 2005-2020 Rich Felker, et al.
${tanpaTeks.join('\n')}
Teks MIT dan Apache-2.0 ada di bawah.

This software is based in part on the work of the Independent JPEG Group.`);
for (const [isi, pemakai] of teks) console.log(`\n${'='.repeat(78)}\n${[...new Set(pemakai)].join('\n')}\n${'-'.repeat(78)}\n${isi}`);
