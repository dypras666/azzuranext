// Dibuat oleh azzuranext setiap kali mulai. Menyalakan server Next.js standalone dengan setelan hemat:
// simpanan, ETag, dan gzip sudah diurus pelayan di depan, jadi Node cukup menyusun halaman.
import modul, { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import http from 'node:http';
import { resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
const akar = process.env.AZN_AKAR, dist = process.env.AZN_DIST, butuh = createRequire(resolve(akar, 'server.js'));
process.env.NODE_ENV = 'production';
process.env.NEXT_TELEMETRY_DISABLED ??= '1';
process.chdir(akar);
// Ditulis sekali per build, setelah halaman-halaman utama sempat dijalankan.
modul.enableCompileCache?.(process.env.AZN_KODE);
setTimeout(() => modul.flushCompileCache?.(), 120000).unref();
const { config: atur } = JSON.parse(readFileSync(resolve(akar, dist, 'required-server-files.json'), 'utf8'));
atur.distDir = './' + dist;
Object.assign(atur, { compress: false, generateEtags: false, cacheMaxMemorySize: Math.min(atur.cacheMaxMemorySize ?? 8388608, 8388608) });
atur.experimental = { ...atur.experimental, isrFlushToDisk: false, preloadEntriesOnStart: false, imgOptConcurrency: 1, imgOptOperationCache: false };
for (const m of JSON.parse(process.env.AZN_SEBELUM || '[]')) await import(pathToFileURL(resolve(akar, m)).href);
// Halaman yang disusun selagi server data gagal ditandai, supaya tidak menggantikan salinan yang bagus.
let gagal = 0;
const ambil = globalThis.fetch, { emit } = http.Server.prototype, { writeHead } = http.ServerResponse.prototype;
globalThis.fetch = async (...a) => {
  try { const r = await ambil(...a); if (r.status >= 500 || r.status === 429) gagal++; return r; } catch (e) { gagal++; throw e; }
};
http.Server.prototype.emit = function (nama, q, r) { if (nama === 'request') r.gagalAwal = gagal; return emit.apply(this, arguments); };
http.ServerResponse.prototype.writeHead = function (...a) { if (this.gagalAwal !== undefined && this.gagalAwal !== gagal && !this.headersSent) this.setHeader('x-azn-ragu', '1'); return writeHead.apply(this, a); };
if (!atur.cacheHandler) {
  atur.cacheHandler = fileURLToPath(new URL('./ingat.cjs', import.meta.url));
  // Next mengukur setiap halaman jadi dengan JSON.stringify hanya untuk batas 2 MB data fetch. Untuk halaman hasilnya tidak dipakai.
  const asli = JSON.stringify;
  JSON.stringify = function (v, ...sisa) { return v !== null && typeof v === 'object' && v.kind === 'APP_PAGE' && 'rscData' in v ? '' : asli(v, ...sisa); };
}
process.env.__NEXT_PRIVATE_STANDALONE_CONFIG = JSON.stringify(atur);
butuh('next');
const { startServer } = butuh('next/dist/server/lib/start-server');
await startServer({ dir: akar, isDev: false, config: atur, hostname: '127.0.0.1', port: Number(process.env.PORT), allowRetry: false });
