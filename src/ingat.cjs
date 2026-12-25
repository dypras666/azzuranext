// Dibuat oleh azzuranext setiap kali mulai. Pengganti simpanan bawaan Next.js supaya tidak ada yang ditulis ke disk.
// Jawaban jadi sudah disimpan pelayan di depan. Di sini cukup hasil fetch dan beberapa halaman terakhir, di RAM saja.
const { readFileSync } = require('node:fs');
const { createRequire } = require('node:module');
const { join } = require('node:path');
const akar = process.env.AZN_AKAR, BATAS = (+process.env.AZN_INGAT_MB || 4) * 1048576;
const modul = createRequire(join(akar, 'server.js'))('next/dist/server/lib/incremental-cache/file-system-cache'), Dasar = modul.default || modul;
const { routes = {} } = JSON.parse(readFileSync(join(akar, process.env.AZN_DIST, 'prerender-manifest.json'), 'utf8'));
// Halaman yang tidak pernah berubah boleh dibaca dari hasil build. Yang lain harus disusun baru.
const tetap = new Set(Object.keys(routes).filter((k) => routes[k].initialRevalidateSeconds === false));
const ingat = new Map();
let total = 0;

const kini = () => Math.floor(performance.timeOrigin + performance.now());
const buang = (k) => { const x = ingat.get(k); if (x) { ingat.delete(k); total -= x.ukuran; } };
function ukur(v) {
  // teks yang memuat satu saja huruf di luar Latin-1 memakai dua byte per huruf
  let n = 1000 + 2 * ((v.data?.body?.length || 0) + (v.html?.length || 0)) + (v.rscData?.length || 0) + (v.body?.length || 0);
  if (v.segmentData) for (const b of v.segmentData.values()) n += b.length;
  return n;
}

module.exports = class Ingat extends Dasar {
  constructor(o) { super({ ...o, flushToDisk: false, maxMemoryCacheSize: 0 }); }
  async get(kunci, ctx) {
    const x = ingat.get(kunci);
    if (x) {
      const umur = x.value.kind === 'FETCH' ? ctx.revalidate || x.value.revalidate || false : x.cacheControl?.revalidate;
      // Yang lewat umurnya tidak dipakai lagi: salinan lamanya sudah dipegang pelayan di depan, jadi yang disusun sekarang harus dari data baru.
      if (umur === false || (kini() - x.lastModified) / 1000 < umur) { ingat.delete(kunci); ingat.set(kunci, x); return x; }
      buang(kunci);
      return null;
    }
    if (ctx.kind === 'FETCH') return null;
    const i = kunci.indexOf('/$/'), jalur = i < 0 ? kunci : kunci.slice(i + 2);
    return ctx.isFallback || tetap.has(jalur === '/index' ? '/' : jalur) ? super.get(kunci, ctx) : null;
  }
  async set(kunci, value, ctx) {
    buang(kunci);
    if (!value) return;
    const ukuran = ukur(value);
    if (ukuran > BATAS / 2) return;
    ingat.set(kunci, { value, lastModified: kini(), cacheControl: ctx.fetchCache ? undefined : ctx.cacheControl, ukuran });
    total += ukuran;
    for (const k of ingat.keys()) { if (total <= BATAS) break; buang(k); }
  }
  async revalidateTag(...a) {
    ingat.clear();
    total = 0;
    // semua simpanan di depan dianggap hangus, supaya perubahan langsung terlihat
    if (process.platform !== 'win32') process.kill(process.ppid, 'SIGUSR2');
    return super.revalidateTag(...a);
  }
  resetRequestCache() {}
};
