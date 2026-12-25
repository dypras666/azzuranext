// Dibuat oleh azzuranext setiap kali mulai. Pengganti simpanan bawaan Next.js supaya tidak ada yang ditulis ke disk.
// Jawaban jadi sudah disimpan pelayan di depan. Di sini cukup hasil fetch dan beberapa halaman terakhir, di RAM saja.
const { isAscii, isUtf8 } = require('node:buffer');
const { readFileSync, statSync } = require('node:fs');
const { createRequire } = require('node:module');
const { join } = require('node:path');
const akar = process.env.AZN_AKAR, BATAS = (+process.env.AZN_INGAT_MB || 2) * 1048576;
const modul = createRequire(join(akar, 'server.js'))('next/dist/server/lib/incremental-cache/file-system-cache'), Dasar = modul.default || modul;
const DAFTAR = join(akar, process.env.AZN_DIST, 'prerender-manifest.json'), { routes = {} } = JSON.parse(readFileSync(DAFTAR, 'utf8'));
// Halaman yang tidak pernah berubah boleh dibaca dari hasil build. Yang lain harus disusun baru.
const tetap = new Set(Object.keys(routes).filter((k) => routes[k].initialRevalidateSeconds === false));
// Kecuali sudah ada revalidatePath atau revalidateTag sesudah build. Next hanya mengingatnya selama hidup, sedangkan pelayan di depan mencatatnya di berkas `tanda`.
try { if (readFileSync(join(process.env.AZN_KODE, '../tanda'), 'utf8').split(' ')[1] * 1000 > statSync(DAFTAR).mtimeMs) tetap.clear(); } catch { /* belum pernah */ }
/** Revalidate dengan syarat "hanya kalau sudah ada" dijawab Next dengan halaman 404. Tanpa salinan apa pun, ia menunggu dirinya sendiri. */
const perlu404 = (kunci) => kunci.endsWith('/_not-found') && !!globalThis.__aznJalan?.ada((r) => r.req.headers['x-prerender-revalidate-if-generated']);
const ingat = new Map();
let total = 0;

const kini = () => Math.floor(performance.timeOrigin + performance.now());
const buang = (k) => { const x = ingat.get(k); if (x) { ingat.delete(k); total -= x.ukuran; } };
// Satu saja huruf di luar Latin-1 membuat V8 memakai dua byte untuk setiap huruf.
const berat = (x) => (typeof x === 'string' ? (/[^\x00-\xff]/.test(x) ? 2 : 1) * x.length : x?.length || 0);
function ukur(v) {
  let n = 1000 + berat(v.data?.azn ? v.data.azn.isi : v.data?.body) + berat(v.html) + berat(v.rscData) + berat(v.body);
  // Segmen yang belum disusun (tambal.cjs) tidak memakan tempat, bahannya sudah terhitung di rscData.
  if (v.segmentData?.values) for (const b of v.segmentData.values()) n += b.length;
  return n;
}
/** Hasil fetch diserahkan Next sebagai base64, dan hasil unstable_cache (tanpa alamat) sebagai JSON. Yang disimpan bentuk terkecilnya. */
function ringkas(v) {
  const { headers, status, url, body } = v.data;
  if (typeof body !== 'string') return v;
  if (!url) return /[^\x00-\xff]/.test(body) ? { ...v, data: { ...v.data, body: Buffer.from(body.replace(/[^\x00-\xff]/g, (c) => '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0')), 'latin1').latin1Slice() } } : v;
  if (!globalThis.__azn?.siap.jawab) return v;
  // byte aslinya lebih kecil seperempat dan langsung bisa dibaca
  const isi = Buffer.from(body, 'base64');
  if (!isUtf8(isi) || isi[0] === 0xEF) return v;
  return { ...v, data: Object.defineProperty({ headers, status, url, get body() { return isi.toString('base64'); } }, 'azn', { value: { isi, ascii: isAscii(isi) } }) };
}

module.exports = class Ingat extends Dasar {
  constructor(o) { super({ ...o, flushToDisk: false, maxMemoryCacheSize: 0 }); }
  async get(kunci, ctx) {
    const x = ingat.get(kunci);
    if (x) {
      const umur = x.value.kind === 'FETCH' ? ctx.revalidate || x.value.revalidate || false : x.cacheControl?.revalidate;
      // Yang lewat umurnya tidak dipakai lagi: salinan lamanya sudah dipegang pelayan di depan, jadi yang disusun sekarang harus dari data baru.
      if (umur === false || (kini() - x.lastModified) / 1000 < umur) { ingat.delete(kunci); ingat.set(kunci, x); return x; }
      if (perlu404(kunci)) return x;
      buang(kunci);
      return null;
    }
    if (ctx.kind === 'FETCH') return null;
    const i = kunci.indexOf('/$/'), jalur = i < 0 ? kunci : kunci.slice(i + 2);
    return ctx.isFallback || tetap.has(jalur === '/index' ? '/' : jalur) || perlu404(kunci) ? super.get(kunci, ctx) : null;
  }
  async set(kunci, value, ctx) {
    buang(kunci);
    // Halaman dan hasil unstable_cache yang disusun selagi server data gagal tidak diingat. Jawaban fetch yang gagal memang tidak pernah sampai ke sini.
    if (!value || (!value.data?.url && globalThis.__aznJalan?.ragu())) return;
    if (value.kind === 'FETCH') value = ringkas(value);
    const ukuran = ukur(value);
    if (ukuran > BATAS / 2) return;
    ingat.set(kunci, { value, lastModified: kini(), cacheControl: ctx.fetchCache ? undefined : ctx.cacheControl, ukuran });
    total += ukuran;
    for (const k of ingat.keys()) { if (total <= BATAS) break; buang(k); }
  }
  async revalidateTag(...a) {
    ingat.clear();
    tetap.clear();
    total = 0;
    // semua simpanan di depan dianggap hangus, supaya perubahan langsung terlihat
    if (process.platform !== 'win32') process.kill(process.ppid, 'SIGUSR2');
    return super.revalidateTag(...a);
  }
  resetRequestCache() {}
};
