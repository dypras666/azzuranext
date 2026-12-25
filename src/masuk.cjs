// Dibuat oleh azzuranext setiap kali mulai. Menyalakan server Next.js standalone dengan setelan hemat:
// simpanan, ETag, dan gzip sudah diurus pelayan di depan, jadi Node cukup menyusun halaman.
'use strict';
const Modul = require('node:module'), fs = require('node:fs'), http = require('node:http'), path = require('node:path'), { pathToFileURL } = require('node:url');
const akar = fs.realpathSync(process.env.AZN_AKAR), dist = fs.realpathSync(path.join(akar, process.env.AZN_DIST)) + path.sep, kode = process.env.AZN_KODE, MULAI = 'next/dist/server/lib/start-server';
process.env.NODE_ENV = 'production';
process.env.NEXT_TELEMETRY_DISABLED ??= '1';
process.chdir(akar);
const { config: atur } = JSON.parse(fs.readFileSync(dist + 'required-server-files.json', 'utf8'));
atur.distDir = './' + process.env.AZN_DIST;
Object.assign(atur, { compress: false, generateEtags: false, cacheMaxMemorySize: Math.min(atur.cacheMaxMemorySize ?? 8388608, 8388608) });
// Simpanan buatan aplikasi dipakai apa adanya. Begitu juga simpanan bawaan kalau halamannya boleh sebagian jadi (cacheComponents), karena Next menyegarkannya dari sana.
const sebagian = atur.cacheComponents || atur.experimental?.cacheComponents || atur.experimental?.ppr, { cacheHandler: punya } = atur, milikSendiri = !punya && !sebagian;
atur.experimental = { ...atur.experimental, ...(sebagian ? {} : { isrFlushToDisk: false }), preloadEntriesOnStart: false, imgOptConcurrency: 1, imgOptOperationCache: false };

// Modul Next.js diminta atas nama server.js, sama seperti aslinya.
const pangkal = new Modul(path.join(akar, 'server.js'));
pangkal.filename = pangkal.id;
pangkal.paths = Modul._nodeModulePaths(akar);
if (punya) globalThis.__aznSimpanan = punya.startsWith('file:') ? punya : pathToFileURL(path.resolve(dist, punya)).href;
atur.cacheHandler = path.join(__dirname, milikSendiri ? 'ingat.cjs' : 'terusan.mjs');
let catat;
if (process.env.AZN_TAMBAL === '0') {
  Modul.enableCompileCache?.(kode);
  catat = () => Modul.flushCompileCache?.();
} else {
  const next = path.join(Modul._resolveFilename(MULAI, pangkal), '../../..') + path.sep, { tambal, bawaan } = require('./tambal.cjs');
  bawaan();
  // Tambalannya mengandalkan ingat.cjs, jadi aplikasi yang simpanannya tidak diganti memakai kode Next.js apa adanya.
  catat = require('./muat.cjs')({ akar: pangkal, dist, next, kode, tambal: milikSendiri ? tambal(pangkal) : tambal() });
}
// Kode jadinya ditulis sekali per build, setelah halaman-halaman utama sempat dijalankan.
setTimeout(catat, (process.env.AZN_CATAT || 120) * 1000).unref();
process.on('exit', (k) => { if (k !== 1) catat(); });

async function nyalakan() {
  for (const m of JSON.parse(process.env.AZN_SEBELUM || '[]')) await import(m.startsWith('file:') ? m : pathToFileURL(path.resolve(akar, m)).href);
  // Halaman yang disusun selagi server data gagal ditandai, supaya tidak menggantikan salinan yang bagus.
  // Next menyusun satu kali untuk semua yang meminta halaman yang sama, jadi yang datang belakangan mewarisi tandanya.
  // Halaman yang disimpan baru dikirim setelah jadi, jadi jawaban yang kepalanya sudah terkirim tidak ikut ditandai: itu hanya aliran yang masih panjang.
  const jalan = new Set(), lahir = new WeakMap(), ada = (f) => { for (const x of jalan) if (f(x)) return true; return false; };
  let akhir = -Infinity;
  const gagal = () => { akhir = performance.now(); for (const r of jalan) if (!r.headersSent) r.aznRagu = 1; };
  // Next menyimpan halamannya sesaat sesudah atau sebelum mengirimnya, jadi tandanya masih berlaku sebentar.
  globalThis.__aznJalan = { ada, ragu: () => { const t = performance.now(); return t - akhir < 5000 || ada((r) => r.aznRagu && !(t - r.aznKirim > 1000)); } };
  const ambil = globalThis.fetch, { emit, close } = http.Server.prototype, { writeHead } = http.ServerResponse.prototype, { subscribe } = require('node:diagnostics_channel');
  globalThis.fetch = async (...a) => {
    try { const r = await ambil(...a); if (r.status >= 500 || r.status === 429) gagal(); return r; } catch (e) { if (e?.name !== 'ResponseAborted') gagal(); throw e; }
  };
  // Sambungan yang putus di tengah isi baru ketahuan saat isinya dibaca, dan galatnya selalu berkode. Yang tidak berkode berarti dibatalkan:
  // oleh aplikasi, karena pembacanya pergi (ResponseAborted), atau karena isinya tidak pernah dibaca. Batas waktu dihitung selama halaman yang menunggunya belum jadi.
  subscribe('undici:request:create', ({ request }) => { lahir.set(request, performance.now()); });
  subscribe('undici:request:error', ({ request, error: e }) => { if (typeof e?.code === 'string' ? e.code !== 'UND_ERR_ABORTED' : e?.name === 'TimeoutError' && ada((r) => !r.headersSent && r.aznMulai <= lahir.get(request))) gagal(); });
  http.Server.prototype.emit = function (nama, q, r) {
    if (nama === 'request') {
      r.aznJalur = q.url.split('?', 1)[0];
      r.aznMulai = performance.now();
      // hanya dari yang ditandai langsung, supaya halaman yang tidak pernah sepi tidak mewariskannya terus-menerus
      r.aznRagu = ada((x) => x.aznRagu === 1 && !x.headersSent && x.aznJalur === r.aznJalur) ? 2 : 0;
      jalan.add(r);
      // Penyusunan tetap diteruskan Next walau pemintanya pergi, dan peminta berikutnya memakai hasil yang sama.
      r.once('close', () => { if (r.headersSent) jalan.delete(r); else setTimeout(() => jalan.delete(r), 30000).unref(); });
    }
    return emit.apply(this, arguments);
  };
  // Next baru berhenti setelah semua sambungan putus, padahal siaran bisa tidak pernah selesai.
  http.Server.prototype.close = function (...a) { setTimeout(() => this.closeAllConnections(), 500).unref(); return close.apply(this, a); };
  http.ServerResponse.prototype.writeHead = function (...a) { if (this.aznRagu && !this.headersSent) { this.setHeader('x-azn-ragu', '1'); this.aznKirim = performance.now(); } return writeHead.apply(this, a); };
  process.env.__NEXT_PRIVATE_STANDALONE_CONFIG = JSON.stringify(atur);
  pangkal.require('next');
  const { startServer } = pangkal.require(MULAI);
  await startServer({ dir: akar, isDev: false, config: atur, hostname: '127.0.0.1', port: Number(process.env.PORT), allowRetry: false });
}
nyalakan().catch((e) => { console.error(e); process.exit(1); });
