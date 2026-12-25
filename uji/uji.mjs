// Uji dari luar lewat HTTP: node uji/uji.mjs <berkas azzuranext>
// Tiap kelompok punya folder, port, dan pelayan sendiri, sehingga semuanya bisa jalan bersamaan. HANYA=jatah menjalankan satu kelompok saja.
import http from 'node:http';
import net from 'node:net';
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, mkdirSync, readFileSync, writeFileSync, copyFileSync, rmSync, readdirSync, statSync, truncateSync, utimesSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { crc32, deflateSync, gunzipSync } from 'node:zlib';
import { createHash } from 'node:crypto';
import assert from 'node:assert/strict';

const BINER = resolve(process.argv[2]), LINUX = process.platform === 'linux', tunggu = (ms) => new Promise((r) => setTimeout(r, ms));
const REDIRECT = [{ source: '/:file((?!\\.well-known(?:/.*)?)(?:[^/]+/)*[^/]+\\.\\w+)/', internal: true }, { source: '/:notfile((?!\\.well-known(?:/.*)?)(?:[^/]+/)*[^/\\.]+)', internal: true }, { source: '/', has: [{ type: 'query', key: 'page' }], destination: '/x' }];
const JS = 'console.log("halo dunia");\n'.repeat(200), GAMBAR = Buffer.alloc(300000, 7);
const nomor = (r) => +r.teks.match(/<p>\w+ (\d+)/)?.[1];
const penanda = (...x) => createHash('sha256').update(x.join(',')).digest().subarray(0, 12).toString('base64url');
/** PNG berwarna berukuran l x t. */
const png = (l, t) => {
  const potong = (n, b) => { const k = Buffer.alloc(12 + b.length); k.writeUInt32BE(b.length); k.write(n, 4); b.copy(k, 8); k.writeUInt32BE(crc32(k.subarray(4, 8 + b.length)), 8 + b.length); return k; };
  const h = Buffer.alloc(13); h.writeUInt32BE(l); h.writeUInt32BE(t, 4); h.set([8, 2], 8); const b = Buffer.alloc((l * 3 + 1) * t);
  for (let y = 0; y < t; y++) for (let x = 0; x < l; x++) b.set([x * 255 / l, y * 255 / t, (x ^ y) & 255], y * (l * 3 + 1) + 1 + x * 3);
  return Buffer.concat([Buffer.from('89504e470d0a1a0a', 'hex'), potong('IHDR', h), potong('IDAT', deflateSync(b)), potong('IEND', Buffer.alloc(0))]);
};
/** Ukuran WebP lossy tanpa kepala tambahan. */
const ukuranWebp = (b) => { assert.equal(b.toString('latin1', 0, 4) + b.toString('latin1', 8, 16), 'RIFFWEBPVP8 '); return [b.readUInt16LE(26) & 0x3fff, b.readUInt16LE(28) & 0x3fff]; };
// di bawah 20000, karena mulai dari sana port-nya dipakai Node yang dinyalakan pelayan
let port = +process.env.PORT_UJI || 10000 + (process.pid % 900) * 10, lulus = 0, gagal = 0;
// Port milik program lain di komputer ini dilewati. Dicoba di dua alamat, karena Windows mengizinkan keduanya dipakai bersamaan.
const bebas = async (p) => { for (const host of ['127.0.0.1', '0.0.0.0']) if (!(await new Promise((r) => { const s = net.createServer().on('error', () => r(false)).listen(p, host, () => s.close(() => r(true))); }))) return false; return true; };
for (let i = 0; i < 20; i++) if (!(await bebas(port + i)) || !(await bebas(port + i + 500))) { port += 20; i = -1; }

function arena(setelan = {}) {
  const PORT = port++, dir = mkdtempSync(join(process.env.FOLDER_UJI || tmpdir(), 'azn-'));
  const tulis = (p, isi) => { mkdirSync(join(dir, p, '..'), { recursive: true }); writeFileSync(join(dir, p), typeof isi === 'string' || Buffer.isBuffer(isi) ? isi : JSON.stringify(isi)); };
  const a = { PORT, dir, tulis, log: '', proses: null };
  a.atur = (x) => tulis('azzuranext.json', { node: process.execPath, opsiNode: [], sebelum: ['./sebelum.mjs'], lingkungan: { DARI_ATUR: 'ya' }, simpan: { '/paksa/': 5 }, tidur: 300, tunda: 1, ...x });
  tulis('.next/BUILD_ID', 'uji1');
  tulis('.next/required-server-files.json', { config: { trailingSlash: true, basePath: '', i18n: null, compress: true, images: { path: '/_next/image/', formats: ['image/webp'] }, experimental: { isrFlushToDisk: true } } });
  tulis('.next/routes-manifest.json', { redirects: REDIRECT, headers: [{ source: '/bertajuk/:path*' }], rewrites: { beforeFiles: [], afterFiles: [{ source: '/2021/:path*', destination: '/cari/:path*' }], fallback: [] } });
  tulis('.next/server/middleware-manifest.json', { middleware: { '/': { matchers: [{ originalSource: '/dalam/:path*' }] } } });
  tulis('.next/prerender-manifest.json', { routes: { '/': { initialRevalidateSeconds: 1, dataRoute: '/index.rsc' }, '/robots.txt': { initialRevalidateSeconds: false, dataRoute: null }, '/peta.xml': { initialRevalidateSeconds: 1, initialExpireSeconds: 1000, dataRoute: null } }, dynamicRoutes: { '/[t]/[b]/[h]/[slug]': { dataRoute: '/[t]/[b]/[h]/[slug].rsc' }, '/lama8/[slug]': { dataRoute: '/lama8/[slug].rsc', renderingMode: 'PARTIALLY_STATIC' } } });
  tulis('.next/static/chunks/app/[slug]/a.js', JS); tulis('.next/rahasia.txt', 'rahasia'); tulis('public/logo.png', GAMBAR); tulis('public/bertajuk/x.txt', 'x'); tulis('public/kosong.txt', '');
  tulis('sebelum.mjs', 'globalThis.sebelumJalan = true;'); tulis('server.js', ''); tulis('node_modules/next/package.json', { name: 'next', main: 'index.js' }); tulis('node_modules/next/index.js', '');
  mkdirSync(join(dir, 'node_modules/next/dist/server/lib'), { recursive: true }); copyFileSync(new URL('./next-palsu.cjs', import.meta.url), join(dir, 'node_modules/next/dist/server/lib/start-server.js'));
  a.minta = (path, { cara = 'GET', tajuk = {}, badan, putus, awal, batas = 15000 } = {}) => new Promise((ya, tidak) => {
    const q = http.request({ host: '127.0.0.1', port: PORT, path, method: cara, headers: { 'accept-encoding': 'gzip', 'user-agent': 'Mozilla/5.0 Chrome/140', ...tajuk }, agent: false, timeout: batas }, (r) => {
      const b = []; r.on('data', (d) => { b.push(d); if (awal && b.length === 1) awal(d); });
      r.on('end', () => { const m = Buffer.concat(b); ya({ status: r.statusCode, t: r.headers, mentah: m, teks: (r.headers['content-encoding'] === 'gzip' && m.length ? gunzipSync(m) : m).toString() }); }); r.on('error', tidak);
    });
    q.on('error', tidak); q.on('timeout', () => q.destroy(new Error('tidak dijawab: ' + path))); if (putus) setTimeout(() => { q.destroy(); ya(); }, putus); q.end(badan);
  });
  /** Peminta yang lambat: mengirim teks mentah, lalu diam tanpa membaca jawabannya. */
  a.diam = (teks) => new Promise((ya, tidak) => { const s = net.connect(PORT, '127.0.0.1', () => s.write(teks, () => ya(s))); s.on('error', tidak); s.pause(); });
  /** Mengirim teks mentah, lalu mengembalikan jawabannya apa adanya. */
  a.mentah = (teks) => new Promise((ya, tidak) => { let b = ''; const s = net.connect(PORT, '127.0.0.1', () => s.write(teks)); s.on('data', (d) => { b += d.toString('latin1'); }); s.on('close', () => ya(b)); s.on('error', tidak); });
  a.nyala = async (env = {}) => {
    a.log = ''; a.proses = spawn(BINER, [dir], { env: { ...process.env, PORT, ...env } });
    for (const s of [a.proses.stdout, a.proses.stderr]) s.on('data', (d) => { a.log += d; });
    for (let i = 0; i < 100; i++) { try { await a.minta('/_next/static/x'); return; } catch { await tunggu(30); } }
    throw new Error('tidak menyala: ' + a.log);
  };
  a.padam = async () => { const p = a.proses; if (!p || p.exitCode !== null || p.signalCode) return; const s = new Promise((r) => p.on('exit', r)); p.kill('SIGTERM'); const t = setTimeout(() => p.kill('SIGKILL'), 9000); await s; clearTimeout(t); };
  a.hitung = async () => JSON.parse((await a.minta('/__hitung/')).teks);
  a.kali = async (j) => (await a.hitung()).hitung[j] || 0;
  a.sampai = async (f, ms = 9000) => { const m = Date.now(); while (!(await f())) { if (Date.now() - m > ms) throw new Error('terlalu lama menunggu: ' + f); await tunggu(50); } };
  a.nyalaan = () => (a.log.match(/Node menyala/g) || []).length;
  a.atur(setelan);
  return a;
}
async function kelompok(nama, setelan, isi) {
  if (process.env.HANYA && process.env.HANYA !== nama) return;
  const a = arena(setelan), mulai = Date.now();
  const uji = async (n, f) => { try { await f(); lulus++; } catch (e) { gagal++; console.log(`GAGAL [${nama}] ${n}\n  ${e.stack.split('\n').slice(0, 9).join('\n  ')}\n  log: ${a.log.slice(-600)}`); } };
  try { await isi(a, uji); } catch (e) { gagal++; console.log(`GAGAL [${nama}] ${e.stack}\n  log: ${a.log.slice(-600)}`); }
  await a.padam().catch(() => {}); await tunggu(400);
  try { rmSync(a.dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }); } catch (e) { console.log('sisa folder uji:', e.message); }
  if (process.env.RINCI) console.log(`${nama}: ${Date.now() - mulai} ms`);
}

const semua = [
  kelompok('berkas', {}, async (a, uji) => {
    const { minta } = a; await a.nyala();
    await uji('js, gambar, HEAD, 304, dan rentang', async () => {
      const u = '/_next/static/chunks/app/%5Bslug%5D/a.js', r = await minta(u);
      assert.equal(r.status, 200); assert.equal(r.teks, JS); assert.equal(r.t['content-encoding'], 'gzip'); assert.equal(r.t['cache-control'], 'public, max-age=31536000, immutable'); assert.equal(r.t['content-type'], 'application/javascript; charset=UTF-8'); assert.match(r.t.vary, /Accept-Encoding/);
      const p = await minta(u, { tajuk: { 'accept-encoding': 'identity' } }); assert.equal(p.mentah.toString(), JS); assert.equal(p.t['content-length'], String(JS.length)); assert.equal(p.t['content-encoding'], undefined);
      const s = await minta(u, { tajuk: { 'if-none-match': r.t.etag } }); assert.equal(s.status, 304); assert.equal(s.mentah.length, 0);
      assert.equal((await minta(u, { tajuk: { 'if-modified-since': r.t['last-modified'] } })).status, 304);
      const k = await minta(u, { cara: 'HEAD' }); assert.equal(k.status, 200); assert.equal(k.mentah.length, 0); assert.equal(+k.t['content-length'], r.mentah.length);
      const g = await minta('/logo.png'); assert.ok(g.mentah.equals(GAMBAR)); assert.equal(g.t['cache-control'], 'public, max-age=0'); assert.equal(g.t['content-encoding'], undefined);
      const q = await minta('/logo.png', { tajuk: { range: 'bytes=10-19' } }); assert.equal(q.status, 206); assert.equal(q.mentah.length, 10); assert.equal(q.t['content-range'], 'bytes 10-19/300000');
      assert.equal((await minta('/logo.png', { tajuk: { range: 'bytes=300000-' } })).status, 416); assert.equal((await minta('/_next/static/chunks/app/[slug]/a.js', { tajuk: { range: 'bytes=900000-' } })).t['cache-control'], 'no-store');
      const h = await minta('/logo.png', { cara: 'HEAD' }); assert.equal(h.t['content-length'], '300000'); assert.equal(h.mentah.length, 0);
      const o = await minta('/kosong.txt'); assert.equal(o.status, 200); assert.equal(o.mentah.length, 0);
    });
    await uji('tidak bisa keluar folder', async () => {
      for (const p of ['/_next/static/../rahasia.txt', '/_next/static/%2e%2e/rahasia.txt', '/_next/static/..%2frahasia.txt', '/_next/static/chunks/../../rahasia.txt', '/_next/static/%5c..%5crahasia.txt', '/_next/static//etc/passwd', '/_next/static/%00']) { const r = await minta(p); assert.equal(r.status, 404, p); assert.ok(!r.teks.includes('rahasia'), p); }
      assert.notEqual((await minta('/..%2f.next/rahasia.txt')).teks, 'rahasia'); assert.notEqual((await minta('/../.next/rahasia.txt')).teks, 'rahasia');
    });
    await uji('pengunduh yang berhenti membaca tidak menahan yang lain', async () => {
      a.tulis('public/besar.bin', ''); truncateSync(join(a.dir, 'public/besar.bin'), 64 << 20); await a.padam(); await a.nyala();
      const s = await Promise.all(Array.from({ length: 12 }, () => a.diam('GET /besar.bin HTTP/1.1\r\nHost: a\r\n\r\n'))); await tunggu(500);
      const m = Date.now(); assert.ok((await minta('/logo.png')).mentah.equals(GAMBAR)); assert.ok(Date.now() - m < 1000, `${Date.now() - m} ms`); s.forEach((x) => x.destroy());
      const u = await minta('/besar.bin'); assert.equal(u.mentah.length, 64 << 20);
    });
    await uji('redirect garis miring', async () => {
      const r = await minta('/berita?page=2'); assert.equal(r.status, 308); assert.equal(r.t.location, '/berita/?page=2'); assert.equal(r.t.refresh, '0;url=/berita/?page=2'); assert.equal(r.teks, '/berita/?page=2'); assert.equal(r.t['x-dari'], 'alih');
      assert.equal((await minta('/logo.png/')).t.location, '/logo.png');
      assert.equal((await minta('//jahat.contoh')).t.location, undefined, 'tidak boleh redirect ke luar');
      assert.equal((await minta('/a%0d%0aX-Jahat:1')).t['x-jahat'], undefined);
    });
    await uji('jalur middleware dan tajuk khusus diserahkan ke Node', async () => { assert.equal((await minta('/dalam/x/')).t['x-dari'], 'node'); assert.equal((await minta('/bertajuk/x.txt')).status, 404, 'Node palsu yang menjawab'); });
    await uji('setelan hemat dan modul awal sampai ke Node', async () => { const h = await a.hitung(); assert.deepEqual([h.compress, h.flush, h.sebelum, h.dariAtur], [false, false, true, 'ya']); });
  }),
  kelompok('simpanan', {}, async (a, uji) => {
    const { minta, kali } = a; await a.nyala(); await a.hitung();
    await Promise.all([
      uji('ISR: tersimpan, basi disajikan dulu lalu disegarkan', async () => {
        const r = await minta('/isr/'), b = await minta('/isr/'); assert.equal(nomor(r), 1); assert.equal(nomor(b), 1); assert.equal(r.t['x-nextjs-cache'], 'MISS'); assert.equal(b.t['x-nextjs-cache'], 'HIT'); assert.equal(b.t['x-dari'], 'simpanan');
        assert.equal(b.t['cache-control'], 's-maxage=1, stale-while-revalidate=100000'); assert.equal(b.t['content-encoding'], 'gzip'); assert.match(b.t.vary, /^rsc, .*Accept-Encoding$/); assert.ok(b.t.etag && b.t.date);
        assert.equal((await minta('/isr/', { tajuk: { 'if-none-match': b.t.etag } })).status, 304);
        const p = await minta('/isr/', { tajuk: { 'accept-encoding': 'identity' } }); assert.equal(p.t['content-encoding'], undefined); assert.equal(p.mentah.toString(), b.teks);
        const h = await minta('/isr/', { cara: 'HEAD' }); assert.equal(h.mentah.length, 0); assert.equal(+h.t['content-length'], b.mentah.length);
        await tunggu(2100); const c = await minta('/isr/'); assert.equal(nomor(c), 1, 'yang basi disajikan dulu'); assert.equal(c.t['x-nextjs-cache'], 'STALE');
        await tunggu(400); const d = await minta('/isr/'); assert.equal(nomor(d), 2, 'sudah segar'); assert.notEqual(d.t.etag, b.t.etag);
      }),
      uji('kueri iklan tidak menyusun ulang halaman ISR, kueri bersyarat hanya di jalurnya', async () => {
        for (const [j, n] of [['/2020/01/02/iklan/', [1, 1, 1, 1]], ['/lama1/', [1, 2, 2, 2]]]) { const r = []; for (const q of ['?utm_source=a', '', '?fbclid=b', '?page=2']) r.push(nomor(await minta(j + q))); assert.deepEqual(r, n, j); }
        await minta('/'); assert.equal((await minta('/?page=2')).t['x-dari'], 'node');
      }),
      uji('kueri pengunjung tidak menjadi salinan bersama, juga kalau rutenya tidak dikenali sebagai ISR', async () => { await minta('/lama9/?nama=rahasia'); const r = await minta('/lama9/'); assert.deepEqual([nomor(r), (await a.hitung()).terakhir['/lama9/'].url], [2, '/lama9/']); }),
      uji('salinan bersama tetap diperbarui walau semua pengunjungnya membawa kueri', async () => {
        const j = '/isr-iklan/'; await minta(j); await tunggu(2100); await minta(j + '?fbclid=1'); await tunggu(400);
        assert.equal(nomor(await minta(j + '?fbclid=2')), 2); assert.deepEqual([(await a.hitung()).terakhir[j].url, await kali(j)], [j, 2]);
      }),
      uji('redirect garis miring oleh Node tetap membawa kuerinya', async () => { for (const j of ['/2020/01/02/tanpa-garis', '/2020/01/02/judul.html/']) { await minta(j + '?a=hari%20ini'); assert.equal((await a.hitung()).terakhir[j].url, j + '?a=hari%20ini'); } }),
      uji('halaman yang dialihkan next.config atau hanya sebagian jadi tidak diperlakukan sebagai ISR', async () => { for (const j of ['/2021/01/02/a/', '/lama8/a/']) { await minta(j + '?q=1'); assert.equal((await a.hitung()).terakhir[j].url, j + '?q=1'); } }),
      uji('halaman ISR yang sama dengan kueri berbeda hanya sekali disusun', async () => { const j = '/2020/01/02/lambat/', r = await Promise.all(['', '?utm_source=a', '?fbclid=b'].map((q) => minta(j + q))); assert.deepEqual(r.map(nomor), [1, 1, 1]); assert.equal(await kali(j), 1); }),
      uji('tujuan redirect yang berubah ikut diperbarui', async () => { assert.equal((await minta('/pindah/')).t.location, '/a/'); await tunggu(2100); await minta('/pindah/'); await tunggu(400); assert.equal((await minta('/pindah/')).t.location, '/b/'); }),
      uji('kueri pembaca pertama tidak ikut tertulis di salinan halaman ISR', async () => { await minta('/2020/01/02/kueri/?utm_source=a&surel=b'); assert.equal((await a.hitung()).terakhir['/2020/01/02/kueri/'].url, '/2020/01/02/kueri/'); }),
      uji('data yang sama dengan urutan lain dikenali, jadi salinan dan etag-nya tetap', async () => {
        const j = '/2020/01/02/urut/', r = []; for (let i = 0; i < 4; i++) { if (i) { await minta(j); await tunggu(400); } r.push(await minta(j)); await tunggu(2100); }
        assert.deepEqual(r.map((x) => x.teks === r[0].teks), [true, true, true, false]); assert.deepEqual(r.map((x) => x.t.etag === r[0].t.etag), [true, true, true, false]); assert.match(r[3].teks, /berubah/); assert.equal(await kali(j), 4);
      }),
      uji('rute tetap seperti robots.txt cukup sekali ditanyakan', async () => { const r = [await minta('/robots.txt'), await minta('/robots.txt'), await minta('/robots.txt?a=1')]; assert.deepEqual(r.map((x) => [x.teks, x.t['x-dari']]), [['robots 1', 'node'], ['robots 1', 'simpanan'], ['robots 1', 'simpanan']]); assert.match(r[1].t['cache-control'], /max-age=0/); assert.equal((await minta('/robots.txt', { tajuk: { 'if-none-match': r[1].t.etag } })).status, 304); }),
      uji('peta situs memakai umur dari hasil build', async () => { await minta('/peta.xml'); assert.equal((await minta('/peta.xml')).t['x-dari'], 'simpanan'); await tunggu(2100); assert.equal((await minta('/peta.xml')).t['x-dari'], 'simpanan-basi'); await tunggu(400); assert.equal((await minta('/peta.xml')).teks, 'robots 2'); }),
      uji('jawaban yang menyebut host tidak tercampur antar-host', async () => { const r = []; for (const host of ['a.contoh', '192.0.2.7:3005', 'a.contoh']) r.push((await minta('/rss/', { tajuk: { host } })).teks); assert.deepEqual(r, ['<a>a.contoh 1</a>', '<a>192.0.2.7:3005 2</a>', '<a>a.contoh 1</a>']); const h = []; for (const host of ['a.contoh', 'b.contoh']) h.push(nomor(await minta('/lama5/', { tajuk: { host } }))); assert.deepEqual(h, [1, 1], 'halaman ISR tetap berbagi'); }),
      uji('tajuk X-Forwarded-Host palsu tidak mencemari salinan milik orang lain', async () => { const x = (await minta('/rss2/', { tajuk: { host: 'c.contoh', 'x-forwarded-host': 'jahat.contoh' } })).teks, y = (await minta('/rss2/', { tajuk: { host: 'c.contoh' } })).teks; assert.match(x, /jahat/); assert.match(y, /c\.contoh/); }),
      uji('tajuk alamat yang ganda atau berisi huruf aneh juga tidak', async () => { for (const [i, x] of ['jahat.contoh/?\xe9=', ['', 'jahat.contoh'], ['c.contoh', 'jahat.contoh']].entries()) { const j = `/rss-${i}/`; assert.match((await minta(j, { tajuk: { host: 'c.contoh', 'x-forwarded-host': x } })).teks, /jahat/); assert.equal((await minta(j, { tajuk: { host: 'c.contoh' } })).teks, '<a>c.contoh 2</a>'); } }),
      uji('Range: halaman dijawab utuh dari simpanan, potongan 206 tidak pernah disimpan', async () => {
        const t = { range: 'bytes=0-9' }, r = await minta('/lama6/', { tajuk: t }), b = await minta('/lama6/', { tajuk: t }); assert.deepEqual([r.status, b.status, b.t['x-dari'], nomor(b)], [200, 200, 'simpanan', 1]);
        const p = await minta('/potong/', { tajuk: t }); assert.equal(p.status, 206); assert.equal(p.mentah.length, 10); assert.equal(p.t['content-range'], 'bytes 0-9/4000');
        const u = await minta('/potong/'); assert.equal(u.status, 200); assert.equal(u.mentah.length, 4000); assert.equal((await minta('/potong/')).t['x-dari'], 'simpanan');
      }),
      uji('halaman dinamis tidak disimpan', async () => { const r = await minta('/dinamis/', { tajuk: { cookie: 'saya=1' } }), b = await minta('/dinamis/'); assert.deepEqual([nomor(r), nomor(b)], [1, 2]); assert.match(r.teks, /saya=1/); assert.equal(r.t['content-encoding'], 'gzip'); assert.equal(b.t['x-dari'], 'node'); }),
      uji('halaman dinamis yang sama tidak saling menunggu', async () => { await minta('/dinamis-lambat/'); const m = Date.now(); await Promise.all([1, 2, 3, 4].map(() => minta('/dinamis-lambat/'))); assert.ok(Date.now() - m < 1500, `${Date.now() - m} ms`); }),
      uji('simpan paksa: netral dan hanya untuk nomor halaman', async () => {
        const r = await minta('/paksa/a/', { tajuk: { cookie: 'saya=1' } }), b = await minta('/paksa/a/'); assert.deepEqual([nomor(r), nomor(b)], [1, 1]); assert.match(r.teks, /tanpa cookie/); assert.match(r.t['cache-control'], /no-store/);
        const c = await minta('/paksa/a/?page=2'), d = await minta('/paksa/a/?page=2'); assert.deepEqual([nomor(c), nomor(d)], [2, 2]);
        const e = await minta('/paksa/a/?acak=1'), f = await minta('/paksa/a/?acak=1'); assert.deepEqual([nomor(e), nomor(f)], [3, 4]);
        const { terakhir } = await a.hitung(); assert.match(terakhir['/paksa/a/'].tajuk['user-agent'], /Chrome/); assert.equal(terakhir['/paksa/a/'].tajuk['accept-encoding'], undefined);
      }),
      uji('Set-Cookie dan Vary asing tidak disimpan', async () => { for (const j of ['/cookie/', '/vary/']) { const r = await minta(j), b = await minta(j); assert.deepEqual([nomor(r), nomor(b)], [1, 2], j); } }),
      uji('permintaan kembar hanya sekali disusun', async () => { const r = await Promise.all(Array.from({ length: 12 }, () => minta('/lambat1/'))); assert.ok(r.every((x) => nomor(x) === 1)); assert.equal(await kali('/lambat1/'), 1); }),
      uji('peminta yang pergi tidak menyia-nyiakan susunan', async () => { await minta('/lambat2/', { putus: 150 }); await a.sampai(async () => (await minta('/lambat2/')).t['x-dari'] === 'simpanan'); assert.equal(await kali('/lambat2/'), 1); }),
      uji('gambar dipisah per format, urutan kueri bebas', async () => {
        const w = { accept: 'image/webp,*/*' }, r = await minta('/_next/image/?url=%2Fa&w=640&q=75', { tajuk: w }), b = await minta('/_next/image/?q=75&url=%2Fa&w=640', { tajuk: w }), c = await minta('/_next/image/?url=%2Fa&w=640&q=75', { tajuk: { accept: 'image/png' } });
        assert.equal(r.t['content-type'], 'image/webp'); assert.equal(b.t['x-dari'], 'simpanan'); assert.ok(r.mentah.equals(b.mentah)); assert.equal(c.t['content-type'], 'image/jpeg'); assert.equal(r.t.etag, '"gambar"'); assert.equal(r.t['content-encoding'], undefined);
      }),
      uji('RSC: per ragam, penanda diperiksa', async () => {
        const t = { rsc: '1', 'next-router-prefetch': '1', 'next-router-segment-prefetch': '/_tree' }, u = (n) => `/rsc/?_rsc=${penanda('1', '/_tree', '0', n)}`;
        const r = await minta(u('/a'), { tajuk: { ...t, 'next-url': '/a' } }), b = await minta(u('/b'), { tajuk: { ...t, 'next-url': '/b' } }); assert.equal(r.teks, b.teks, 'halaman asal tidak membedakan salinan'); assert.equal(b.t['x-dari'], 'simpanan'); assert.equal(r.t['content-type'], 'text/x-component');
        assert.equal((await minta('/rsc/?_rsc=salah', { tajuk: { ...t, 'next-url': '/a' } })).t['x-dari'], 'node');
        const l = await minta(`/rsc/?_rsc=${penanda('1', '/_index', '0', '0')}`, { tajuk: { ...t, 'next-router-segment-prefetch': '/_index' } }); assert.notEqual(l.teks, r.teks);
        assert.equal((await a.hitung()).terakhir['/rsc/'].tajuk['next-url'], undefined);
      }),
      uji('tajuk dalam dan mode draf melewati simpanan', async () => { await minta('/lama2/'); for (const t of [{ 'x-prerender-revalidate': 'x' }, { 'x-middleware-subrequest': 'x' }, { cookie: 'a=1; __prerender_bypass=x' }, { authorization: 'Bearer x' }]) assert.equal((await minta('/lama2/', { tajuk: t })).t['x-dari'], 'node', JSON.stringify(t)); }),
    ]);
  }),
  kelompok('aliran', { hilang: `http://127.0.0.1:${port + 500}`, teruskan: { '/api/': `http://127.0.0.1:${port + 500}//`, '/unggah/': `http://127.0.0.1:${port + 500}/ember/foto/` } }, async (a, uji) => {
    const { minta, kali } = a, ASAL = a.PORT + 500 + 0; await a.nyala();
    const asal = http.createServer(async (q, r) => {
      let b = ''; for await (const c of q) b += c;
      if (q.headers.range === 'bytes=99-') { r.writeHead(416, { 'Content-Range': 'bytes */5' }); return r.end(); }
      if (q.url === '/ember/foto/a.jpg') { r.writeHead(q.headers.range ? 206 : 200, { 'Content-Type': 'image/jpeg', ETag: '"x"', 'x-amz-rahasia': '1', 'Set-Cookie': 'a=1', ...(q.headers.range ? { 'Content-Range': 'bytes 0-1/5' } : {}) }); return r.end(q.headers.range ? 'fo' : `foto${q.headers.cookie || q.headers.authorization || '!'}`); }
      if (q.url.includes('..') || q.url.includes('%2e')) { r.writeHead(200); return r.end('tembus'); }
      if (q.url.startsWith('/ember/')) { r.writeHead(403, { 'Content-Type': 'application/xml' }); return r.end('<Error>rahasia</Error>'); }
      if (q.url === '/api/pindah') { r.writeHead(307, { Location: `http://127.0.0.1:${ASAL}/api/lain` }); return r.end(); }
      r.writeHead(200, { 'Content-Type': 'application/json' }); r.end(JSON.stringify({ url: q.url, cara: q.method, t: q.headers, b, soket: q.socket.remotePort }));
    });
    await new Promise((r) => asal.listen(ASAL, '127.0.0.1', r));
    await uji('POST diteruskan utuh', async () => { const b = 'x'.repeat(200000), r = await minta('/kirim/', { cara: 'POST', badan: b }); assert.equal(r.status, 201); assert.match(r.teks, /^terima 200000 xxx/); });
    await uji('penolakan dini dari Node sampai ke pengirimnya', async () => { const b = 'x'.repeat(3e6); for (let i = 0; i < 6; i++) assert.equal((await minta('/tolak/', { cara: 'POST', badan: b })).status, 413); });
    await uji('jawaban besar dialirkan, tidak disimpan', async () => { const r = await minta('/besar/', { tajuk: { 'accept-encoding': 'identity' } }); assert.equal(r.mentah.length, 10 << 20); assert.equal(r.mentah[r.mentah.length - 1], 106); assert.equal(await kali('/besar/'), 1); await minta('/besar/'); assert.equal(await kali('/besar/'), 2); });
    await uji('jawaban terputus tidak disimpan', async () => { assert.equal((await minta('/putus/')).status, 503); await minta('/putus/'); assert.equal(await kali('/putus/'), 2); });
    await uji('halaman mengalir: potongan awal langsung sampai', async () => { const m = Date.now(); let t1; const r = await minta('/alir/', { awal: () => { t1 = Date.now() - m; } }), t2 = Date.now() - m; assert.ok(t2 - t1 > 400, `${t1} ${t2}`); assert.match(r.teks, /potongan awal.*potongan akhir/s); assert.equal(r.t['content-encoding'], 'gzip'); });
    await uji('server asal: tajuk disaring, alamat pembaca diteruskan', async () => {
      const r = JSON.parse((await minta('/api/posts/1/view?a=1', { cara: 'POST', badan: '{"a":1}', tajuk: { 'cf-connecting-ip': '203.0.113.9', 'cf-ray': 'x', 'x-forwarded-for': '198.51.100.1', 'cdn-loop': 'x', 'content-type': 'application/json' } })).teks);
      assert.equal(r.url, '/api/posts/1/view?a=1'); assert.equal(r.b, '{"a":1}'); assert.equal(r.t['x-forwarded-for'], '203.0.113.9'); assert.equal(r.t['cf-ray'], undefined); assert.equal(r.t['cdn-loop'], undefined); assert.equal(r.t.host, `127.0.0.1:${ASAL}`);
      const p = await minta('/api/pindah'); assert.equal(p.status, 307); assert.equal(p.t.location, '/api/lain'); assert.equal(p.t['x-dari'], 'asal');
      const s = []; for (let i = 0; i < 4; i++) { s.push(JSON.parse((await minta('/api/x')).teks).soket); await tunggu(30); } assert.ok(new Set(s).size <= 2, 'sambungan dipakai ulang');
    });
    await uji('folder unggahan di penyimpanan lain', async () => {
      const r = await minta('/unggah/a.jpg', { tajuk: { cookie: 'saya=1', authorization: 'Bearer x' } }); assert.deepEqual([r.status, r.teks, r.t['content-type'], r.t['cache-control'], r.t['access-control-allow-origin']], [200, 'foto!', 'image/jpeg', 'public, max-age=31536000, immutable', '*']); assert.equal(r.t['x-amz-rahasia'] ?? r.t['set-cookie'], undefined);
      assert.deepEqual([(await minta('/unggah/a.jpg', { tajuk: { range: 'bytes=0-1' } })).status, (await minta('/unggah/a.jpg', { cara: 'HEAD' })).mentah.length], [206, 0]);
      const l = await minta('/unggah/a.jpg', { tajuk: { range: 'bytes=99-' } }); assert.deepEqual([l.status, l.t['cache-control']], [416, 'no-store']);
      const b = await minta('/unggah/tidak-ada.jpg'); assert.equal(b.status, 404); assert.ok(!b.teks.includes('rahasia')); for (const j of ['/unggah/../api/x', '/unggah/%2e%2e/x', '/unggah/a/%2E./x', '/unggah/..%5cx']) assert.equal((await minta(j)).status, 404, j);
    });
    await uji('berkas statis dari build lama diminta ke server lain', async () => assert.equal(JSON.parse((await minta('/_next/static/chunks/lama.js')).teks).url, '/_next/static/chunks/lama.js'));
    await uji('.. tidak bisa keluar dari awalan terusan', async () => { for (const j of ['/_next/static/../../rahasia', '/_next/static/%2e%2e/rahasia', '/api/../rahasia', '/api/%2e%2E/rahasia', '/api/a/..%2f..%2frahasia', '/api/..%5crahasia', '/api/./x']) { const r = await minta(j); assert.equal(r.status, 404, j); assert.ok(!r.teks.includes('tembus'), j); } });
    asal.close(); asal.closeAllConnections();
    await uji('server asal mati dijawab 502', async () => assert.equal((await minta('/api/x')).status, 502));
  }),
  ...[true, false, undefined].map((dalam) => kelompok(dalam ? 'foto' : `foto dari jaringan dalam${dalam === false ? '' : ' di Next.js 15'}`, { jatahBot: dalam ? 1 : 0 }, async (a, uji) => {
    const S = a.PORT + 500, FOTO = png(900, 450), KECIL = png(300, 150), minta = {}, dasar = { path: '/_next/image/', formats: ['image/webp'], deviceSizes: [640, 1600], imageSizes: [128], qualities: [75], minimumCacheTTL: 5000, contentDispositionType: 'attachment', contentSecurityPolicy: "script-src 'none'", dangerouslyAllowLocalIP: dalam };
    a.tulis('.next/required-server-files.json', { config: { trailingSlash: true, basePath: '', i18n: null, experimental: {}, images: { ...dasar, remotePatterns: ['http', 'https'].map((protocol) => ({ protocol, hostname: 'localhost', port: String(S), pathname: '/ember/**' })) } } });
    const s3 = http.createServer((q, r) => {
      minta[q.url] = (minta[q.url] || 0) + 1; const kirim = (st, t, b) => { r.writeHead(st, t); r.end(b); };
      const f = q.url === '/ember/foto2.png' ? KECIL : FOTO;
      if (q.url.startsWith('/ember/foto')) return q.headers['if-none-match'] === '"asli"' ? kirim(304, { ETag: '"asli"' }) : kirim(200, { 'Content-Type': 'image/png', 'Content-Length': f.length, ETag: '"asli"', 'Set-Cookie': 'a=1', 'Cache-Control': 'max-age=9000' }, f);
      if (q.url === '/ember/rusak.png') return kirim(200, { 'Content-Type': 'image/png' }, FOTO.subarray(0, 900));
      if (q.url === '/ember/halaman.png') return kirim(200, { 'Content-Type': 'text/html' }, '<script>jahat()</script>');
      if (q.url === '/ember/pindah.png') return kirim(302, { Location: '/ember/foto1.png' });
      if (q.url === '/ember/goyah.png') return kirim(503, {}, 'sebentar');
      kirim(404, { 'Content-Type': 'application/xml' }, '<Error>rahasia</Error>');
    });
    await new Promise((r) => s3.listen(S, r)); await a.nyala();
    const u = (f, w = 640) => `/_next/image/?url=${encodeURIComponent(`http://localhost:${S}/ember/${f}`)}&w=${w}&q=75`, webp = { accept: 'image/avif,image/webp,*/*' }, bot = { 'user-agent': 'AhrefsBot/7.0', accept: '*/*' }, ambil = (f, tajuk, w) => a.minta(u(f, w), { tajuk });
    if (dalam === undefined) await uji('Next.js 15 ke bawah belum melarangnya', async () => { const [r, b] = [await ambil('foto1.png', webp), await ambil('foto2.png', bot)]; assert.deepEqual([r.status, r.t['x-dari'], b.status, b.t['x-dari'], a.nyalaan()], [200, 'gambar', 200, 'asal', 0]); });
    else if (!dalam) await uji('alamat yang menunjuk ke jaringan dalam ditolak', async () => { assert.equal((await ambil('foto1.png', webp)).status, 503); assert.deepEqual(minta, {}); await a.sampai(() => /jaringan dalam/.test(a.log)); });
    else await Promise.all([
      uji('foto dikecilkan tanpa Node, disimpan, dan tajuknya sama dengan Next', async () => {
        const [r, k] = await Promise.all([ambil('foto1.png', webp), ambil('foto1.png', webp)]); assert.deepEqual([r.status, k.status, minta['/ember/foto1.png']], [200, 200, 1], 'yang bersamaan dikerjakan sekali');
        assert.deepEqual(ukuranWebp(r.mentah), [640, 320]); assert.ok(r.mentah.length > 500 && r.mentah.length < 60000, String(r.mentah.length));
        const t = Object.fromEntries(['content-type', 'cache-control', 'vary', 'content-disposition', 'content-security-policy', 'content-encoding', 'set-cookie', 'x-dari'].map((n) => [n, r.t[n]]));
        assert.deepEqual(t, { 'content-type': 'image/webp', 'cache-control': 'public, max-age=9000, must-revalidate', vary: 'Accept', 'content-disposition': 'attachment; filename="foto1.webp"', 'content-security-policy': "script-src 'none'", 'content-encoding': undefined, 'set-cookie': undefined, 'x-dari': 'gambar' });
        const b = await ambil('foto1.png', webp); assert.equal(b.t['x-dari'], 'simpanan'); assert.ok(b.mentah.equals(r.mentah)); assert.equal((await ambil('foto1.png', { ...webp, 'if-none-match': r.t.etag })).status, 304);
        assert.deepEqual(ukuranWebp((await ambil('foto1.png', webp, 1600)).mentah), [900, 450], 'tidak pernah diperbesar');
      }),
      uji('bot diberi foto asli tanpa diolah, atau salinan yang sudah ada', async () => {
        for (let i = 0; i < 3; i++) { const r = await ambil('foto2.png', bot); assert.deepEqual([r.status, r.t['content-type'], r.t['x-dari'], r.t['x-content-type-options'], r.t['set-cookie'], r.t['cache-control']], [200, 'image/png', 'asal', 'nosniff', undefined, 'public, max-age=9000, must-revalidate']); assert.ok(r.mentah.equals(KECIL)); }
        const s = await ambil('foto2.png', { ...bot, 'if-none-match': '"asli"' }); assert.deepEqual([s.status, s.mentah.length], [304, 0]); assert.equal((await a.minta(u('foto2.png'), { cara: 'HEAD', tajuk: bot })).t['content-length'], String(KECIL.length));
        await ambil('foto2.png', webp); const b = await ambil('foto2.png', bot); assert.deepEqual([b.t['x-dari'], b.t['content-type']], ['simpanan', 'image/webp']);
        const l = await ambil('foto4.png', bot); assert.deepEqual([l.status, l.t['x-dari'], l.t['content-type']], [200, 'gambar', 'image/webp'], 'foto asli yang besar dikecilkan dulu');
      }),
      uji('foto yang hilang dan yang rusak dijawab seperti Next', async () => {
        for (const t of [webp, bot]) { const r = await ambil('hilang.png', t); assert.deepEqual([r.status, r.teks], [404, '"url" parameter is valid but upstream response is invalid']); }
        const r = await ambil('rusak.png', webp); assert.deepEqual([r.status, r.t['content-type'], r.t['cache-control'], r.mentah.length], [200, 'image/png', 'public, max-age=5000, must-revalidate', 900]);
        assert.equal((await ambil('goyah.png', webp)).status, 503);
      }),
    ]);
    if (dalam) await uji('yang tidak biasa tetap dikerjakan Node', async () => {
      assert.equal(a.nyalaan(), 0, 'sejauh ini Node belum pernah menyala'); const n = () => a.kali('/_next/image/');
      let sudah = 0; for (const [j, t] of [[u('pindah.png'), webp], [u('halaman.png'), webp], [u('foto1.png', 641), webp], [u('foto5.png').replace('http%3A', 'https%3A'), webp], [u('../rahasia.png'), webp], ['/_next/image/?url=%2Flogo.png&w=640&q=75', webp], [u('foto3.png'), { accept: 'image/png' }]]) { await a.minta(j, { tajuk: t }); assert.equal(await n(), ++sudah, j); }
      assert.equal(minta['/rahasia.png'] ?? minta['/ember/../rahasia.png'], undefined);
    });
    s3.close(); s3.closeAllConnections();
  })),
  kelompok('basi', { teruskan: { '/unggah/': `http://127.0.0.1:${port + 500}/ember/` } }, async (a, uji) => {
    const { minta, kali } = a; await a.nyala();
    await Promise.all([
      uji('bot diberi salinan basi tanpa menyusun ulang', async () => {
        await minta('/tetap/'); const n = await kali('/tetap/'), bot = { 'user-agent': 'Googlebot/2.1' }; await tunggu(2100);
        const r = await minta('/tetap/', { tajuk: bot }); assert.equal(r.t['x-nextjs-cache'], 'STALE'); await tunggu(300); assert.equal(await kali('/tetap/'), n);
        await minta('/tetap/'); await tunggu(300); assert.equal(await kali('/tetap/'), n + 1); assert.equal((await minta('/tetap/')).t['x-nextjs-cache'], 'HIT', 'isi sama, umurnya diperbarui');
      }),
      uji('halaman rusak bertahan dengan salinan lama, yang dihapus ikut hilang', async () => {
        await minta('/rusak/'); await minta('/dihapus/'); await tunggu(2100); await minta('/rusak/'); await minta('/dihapus/'); await tunggu(400);
        const r = await minta('/rusak/'); assert.equal(r.status, 200); assert.match(r.teks, /masih bagus/); assert.equal((await minta('/dihapus/')).status, 404);
      }),
    ]);
    await uji('build baru: foto dan salinan untuk perayap tidak disusun lagi', async () => {
      const w = { accept: 'image/webp,*/*' }, g = '/_next/image/?url=https%3A%2F%2Fcontoh.id%2Fwaris.png&w=640&q=75', dari = (u) => `/_next/image/?url=${encodeURIComponent(u)}&w=640&q=75`, lokal = ['/logo.png', '/a%20b.png', '/dihapus.png'].map(dari), tetap = ['/unggah/b.png', '/_next/static/media/c.1a2b.png'].map(dari), f = (await minta(g, { tajuk: w })).mentah, x = nomor(await minta('/lama9/')); for (const j of ['/rss9/', '/rss-mati/', '/robots.txt']) await minta(j); for (const u of [...lokal, ...tetap]) await minta(u, { tajuk: w }); await tunggu(400); await a.padam();
      a.tulis('.next/BUILD_ID', 'uji2'); await a.nyala({ GAGAL_NYALA: '1' }); const ahrefs = { 'user-agent': 'AhrefsBot/7.0' };
      // yang lama selesai dikumpulkan begitu folder build sebelumnya hilang
      await a.sampai(() => readdirSync(join(a.dir, '.next/cache/azzuranext')).filter((x) => x.length === 12).length === 1); await tunggu(600);
      const mati = async (j) => { const r = await minta(j, { tajuk: ahrefs }); assert.deepEqual([r.status, r.t['x-dari'], r.t['cache-control']], [200, 'simpanan-lama', 'private, no-store'], `${j} tetap ada walau Node gagal`); };
      await mati('/rss9/'); await mati('/robots.txt'); await a.padam(); await a.nyala({ DATA_MATI: '1' }); await tunggu(600);
      const r = await minta('/lama9/', { tajuk: ahrefs }); assert.deepEqual([nomor(r), r.t['x-dari'], r.t['cache-control']], [x, 'simpanan-lama', 'private, no-store']); const b = await minta(g, { tajuk: w }); assert.equal(b.t['x-dari'], 'simpanan'); assert.ok(b.mentah.equals(f)); assert.equal(a.nyalaan(), 0);
      assert.equal((await minta('/lama9/')).t['x-dari'], 'node', 'pembaca mendapat susunan baru'); assert.equal((await minta('/lama9/', { tajuk: ahrefs })).t['x-dari'], 'simpanan');
      for (const d of ['node', 'simpanan']) for (const j of ['/rss9/', '/robots.txt']) assert.equal((await minta(j, { tajuk: ahrefs })).t['x-dari'], d, `${j} dari build lama disusun lagi juga demi perayap`);
      await mati('/rss-mati/'); assert.equal((await minta('/rss-mati/')).status, 500);
      for (const [daftar, d] of [[lokal, 'node'], [tetap, 'simpanan']]) for (const u of daftar) assert.equal((await minta(u, { tajuk: w })).t['x-dari'], d, `${u}: isi public bisa berganti dengan nama yang sama`);
    });
    if (LINUX) await uji('SIGHUP membuat semua simpanan disusun ulang', async () => { await minta('/lama3/'); await tunggu(1100); a.proses.kill('SIGHUP'); await tunggu(100); const r = await minta('/lama3/'); assert.equal(r.t['x-nextjs-cache'], 'STALE'); await tunggu(300); assert.equal(nomor(await minta('/lama3/')), 2); });
    if (LINUX) await uji('revalidateTag di aplikasi langsung terlihat', async () => { await minta('/lama4/'); await tunggu(1100); a.proses.kill('SIGUSR2'); await tunggu(100); const r = await minta('/lama4/'); assert.equal(nomor(r), 2); assert.equal(r.t['x-dari'], 'node'); });
    if (LINUX) await uji('perubahan dari revalidateTag tidak lupa setelah dinyalakan ulang', async () => { await minta('/lama7/'); await tunggu(1100); a.proses.kill('SIGUSR2'); /* umur dihitung per detik, jadi tunggu detik berikutnya */ await tunggu(1100); await a.padam(); await a.nyala(); assert.equal((await minta('/lama7/')).t['x-dari'], 'node'); assert.equal((await minta('/lama7/')).t['x-dari'], 'simpanan'); });
  }),
  kelompok('hemat', { arsip: 86400, segarBot: 0, jatahBot: 6 }, async (a, uji) => {
    const { minta, kali } = a; await a.nyala(); const hari = new Date().toISOString().slice(0, 10).replaceAll('-', '/'), ahrefs = { 'user-agent': 'Mozilla/5.0 (compatible; AhrefsBot/7.0)' };
    await Promise.all([
      uji('artikel lama segar lebih lama, yang baru tetap mengikuti aplikasi', async () => {
        for (const j of ['/2019/08/24/lama/', `/${hari}/baru/`]) await minta(j); await tunggu(2100);
        assert.equal((await minta('/2019/08/24/lama/')).t['x-dari'], 'simpanan'); assert.equal((await minta(`/${hari}/baru/`)).t['x-dari'], 'simpanan-basi');
        await minta('/isr1/'); await tunggu(2100); assert.equal((await minta('/isr1/')).t['x-dari'], 'simpanan-basi', 'tanpa tanggal');
      }),
      uji('halaman ISR selalu disusun seragam, jadi isi yang sama dikenali', async () => {
        const j = `/${hari}/sama/`, r = await minta(j, { tajuk: { cookie: 'saya=1' } }); assert.match(r.teks, /lengkap/); await tunggu(2100); await minta(j); await tunggu(400); const b = await minta(j); assert.equal(b.t['x-dari'], 'simpanan'); assert.equal(b.t.etag, r.t.etag); assert.equal(await kali(j), 2); assert.equal((await a.hitung()).terakhir[j].tajuk.cookie, undefined);
      }),
      uji('perayap cukup dengan salinan lama, pembaca tetap memicu penyegaran', async () => {
        const samar = { 'user-agent': 'Mozilla/5.0 (X11; Linux x86_64) Chrome/158.0.0.0 Safari/537.36', 'sec-ch-ua': '"Chromium";v="158"' };
        await minta('/isr2/'); await tunggu(2100); for (const t of [ahrefs, samar]) assert.equal((await minta('/isr2/', { tajuk: t })).t['x-dari'], 'simpanan-basi'); await tunggu(300); assert.equal(await kali('/isr2/'), 1);
        await minta('/isr2/', { tajuk: { 'user-agent': 'Googlebot/2.1' } }); await tunggu(300); assert.equal(await kali('/isr2/'), 2, 'segarBot 0 berlaku untuk mesin pencari');
      }),
      uji('peta situs tetap disegarkan demi perayap', async () => { await minta('/peta.xml'); await tunggu(2100); assert.equal((await minta('/peta.xml', { tajuk: ahrefs })).t['x-dari'], 'simpanan-basi'); await tunggu(300); assert.equal(await kali('/peta.xml'), 2); }),
      uji('permintaan yang janggal tidak merusak salinan bersama', async () => {
        await minta('/isr-janggal/'); await minta('/salah-minta/'); await tunggu(2100);
        for (const x of ['HTTP/1.1\r\n', 'HTTP/1.0\r\n', `HTTP/1.1\r\nHost: a\r\nX-Forwarded-Host: ${'a'.repeat(20000)}\r\n`]) assert.match(await a.mentah(`GET /isr-janggal/ ${x}Connection: close\r\n\r\n`), /^HTTP\/1\.[01] 200[^]*x-dari: simpanan-basi/i);
        await minta('/salah-minta/'); await tunggu(400); assert.equal(await kali('/isr-janggal/'), 1, 'tidak ikut menyegarkan'); assert.equal(await kali('/salah-minta/'), 2);
        for (const j of ['/isr-janggal/', '/salah-minta/']) { const r = await minta(j); assert.equal(nomor(r), 1, j); assert.match(r.t['x-dari'], /^simpanan/, j); } await tunggu(300); assert.equal(await kali('/isr-janggal/'), 2);
      }),
      uji('halaman yang tadinya tidak ada: mesin pencari dan pratinjau tautan memicu penyegaran', async () => {
        assert.equal((await minta('/terbit/')).status, 404); await tunggu(2100); assert.equal((await minta('/terbit/', { tajuk: ahrefs })).status, 404); await tunggu(300); assert.equal(await kali('/terbit/'), 1);
        await minta('/terbit/', { tajuk: { 'user-agent': 'facebookexternalhit/1.1' } }); await tunggu(400); assert.equal((await minta('/terbit/')).status, 200);
      }),
      uji('halaman yang meragukan tidak dianggap arsip, juga yang menumpang penyusunannya', async () => {
        const j = '/2019/08/24/ragu-selalu/', t = { rsc: '1' }, u = `/ragu-tumpang/?_rsc=${penanda('0', '0', '0', '0')}`, h = [minta(j), minta('/ragu-tumpang/')]; await tunggu(200); await Promise.all([...h, minta(u, { tajuk: t })]); await tunggu(2100);
        assert.equal(nomor(await minta(j)), 2); assert.equal((await minta(u, { tajuk: t })).t['x-dari'], 'node');
      }),
      uji('halaman yang disusun saat server data gagal tidak menggantikan yang bagus', async () => {
        await Promise.all(['/ragu/', '/ragu-putus/'].map(async (j) => {
          const r = await minta(j); assert.match(r.teks, /bagus/); await tunggu(2100); await minta(j); await tunggu(500); assert.equal(await kali(j), 2);
          const b = await minta(j); assert.match(b.teks, /bagus/, j); await tunggu(300); assert.equal(await kali(j), 2, 'tidak langsung dicoba lagi');
        }));
        const alir = minta('/data-lambat/9000/x/').catch(() => {}); await tunggu(200); assert.equal((await minta('/gagal-ambil/')).status, 200); assert.equal((await a.hitung()).ragu, true); await a.sampai(async () => !(await a.hitung()).ragu, 7000); await alir;
        const s = await minta('/ragu-selalu/'), t = await minta('/ragu-selalu/'); assert.deepEqual([nomor(s), nomor(t), t.t['x-dari'], t.t['x-azn-ragu']], [1, 1, 'simpanan', undefined], 'yang selalu begitu tetap disimpan sebentar');
        await tunggu(2100); assert.equal(nomor(await minta('/ragu-selalu/', { tajuk: { 'user-agent': 'Googlebot/2.1' } })), 2, 'tidak disajikan basi');
      }),
      uji('susunan rute dan kerangka prefetch tidak disusun berulang', async () => {
        const t = { rsc: '1', 'next-router-prefetch': '1' }, p = (seg) => ({ tajuk: { ...t, ...(seg ? { 'next-router-segment-prefetch': seg } : {}) } }), u = (seg) => `${j}?_rsc=${penanda('1', seg || '0', '0', '0')}`, j = `/${hari}/rute/`;
        for (const s of ['/_tree', '/__PAGE__']) await minta(u(s), p(s)); await tunggu(2100); assert.equal((await minta(u('/_tree'), p('/_tree'))).t['x-dari'], 'simpanan');
      }),
    ]);
    // sendirian, karena kegagalan dari uji lain ikut menandai yang sedang disusun
    await uji('halaman yang meragukan tetap dikenali walau peminta pertamanya sudah pergi', async () => {
      const j = '/ragu-ditinggal/'; await minta(j, { putus: 300, tajuk: { authorization: 'x' } }); await minta(j); await tunggu(2100); assert.equal((await minta(j)).t['x-dari'], 'node');
    });
    await uji('jatah halaman baru untuk perayap, yang tersimpan tetap dilayani', async () => {
      // enam per menit berarti sepuluh detik per giliran: yang pertama langsung, dua berikutnya menunggu, sisanya diminta kembali nanti
      const r = await Promise.race([Promise.all([1, 2, 3, 4, 5, 6].map((n) => Promise.race([minta(`/lama-b${n}/`, { tajuk: ahrefs }).catch(() => ({})), tunggu(1500).then(() => ({ status: 'menunggu' }))])))]), s = r.map((x) => x.status);
      assert.deepEqual(['200', '429', 'menunggu'].map((x) => s.filter((y) => String(y) === x).length), [1, 3, 2], s.join()); assert.equal(r.find((x) => x.status === 429).t['retry-after'], '300');
      assert.equal((await minta('/lama-b9/')).status, 200, 'pembaca tidak kena jatah'); assert.equal((await minta('/isr1/', { tajuk: ahrefs })).status, 200);
      assert.equal((await minta('/robots.txt', { tajuk: ahrefs })).status, 200, 'robots.txt tidak ikut dibatasi');
    });
  }),
  kelompok('jatah', { jatahBot: 30 }, async (a, uji) => {
    const { minta, kali } = a; await a.nyala(); const ahrefs = { 'user-agent': 'AhrefsBot/7.0' };
    await uji('perayap yang selesai menunggu giliran memakai halaman yang sudah disusun untuk orang lain', async () => {
      await minta('/'); await minta('/lama-c1/', { tajuk: ahrefs }); const r = minta('/lama-c2/', { tajuk: ahrefs }); await tunggu(500); assert.equal((await minta('/lama-c2/')).t['x-dari'], 'node');
      assert.equal((await r).t['x-dari'], 'simpanan'); assert.equal(await kali('/lama-c2/'), 1);
    });
    await uji('jatah habis: salinan yang sudah tua sekali masih diberikan', async () => {
      const f = join(a.dir, '.next/cache/azzuranext'), semua = (d) => readdirSync(d, { withFileTypes: true }).flatMap((x) => x.isDirectory() ? semua(join(d, x.name)) : [join(d, x.name)]);
      // umurnya dimundurkan jadi 31 hari; salinan c2 dibuat masih boleh dipakai selagi disegarkan
      const t = Math.floor(Date.now() / 1000) - 31 * 86400, tuakan = (j, basi) => {
        const p = semua(f).find((x) => readFileSync(x).includes(j)), b = readFileSync(p), k = Buffer.from(b.toString('latin1').replace(/\n200 \d{10} (\d+) (\d+) /, (_, segar, dulu) => `\n200 ${t} ${segar} ${basi || dulu} `), 'latin1');
        k.writeUInt32LE(b.readUInt32LE(4) + k.length - b.length, 4); writeFileSync(p, k); utimesSync(p, t, t);
      };
      for (const j of ['/rss-a/', '/rss-b/', '/rss-c/']) await minta(j); await tunggu(400); await a.padam(); for (const j of ['/lama-c1/', '/rss-c/']) tuakan(j); for (const j of ['/lama-c2/', '/rss-a/', '/rss-b/']) tuakan(j, 31535940); await a.nyala();
      const s = Array.from({ length: 14 }, (_, n) => minta(`/lama-d${n}/`, { tajuk: ahrefs, putus: 1500 }).catch(() => {})); await tunggu(500);
      assert.match(await a.mentah('GET /lama-c1/ HTTP/1.1\r\nUser-Agent: Mozilla/5.0\r\nConnection: close\r\n\r\n'), /^HTTP\/1\.1 400/, 'permintaan janggal tidak membuang salinannya');
      const r = await minta('/lama-c1/', { tajuk: ahrefs }); assert.deepEqual([r.status, r.t['x-dari'], r.t['cache-control']], [200, 'simpanan-basi', 'private, no-store']); assert.equal((await minta('/lama-baru/', { tajuk: ahrefs })).status, 429);
      const b = await minta('/lama-c2/', { tajuk: ahrefs }); assert.deepEqual([b.t['x-dari'], b.t['cache-control']], ['simpanan-basi', 'private, no-store']); await tunggu(300); assert.equal(await kali('/lama-c2/'), 0, 'menyegarkan demi perayap ikut dibatasi');
      for (const j of ['/rss-a/', '/rss-b/']) assert.equal((await minta(j, { tajuk: ahrefs })).t['x-dari'], 'simpanan-basi'); await tunggu(400); assert.deepEqual([await kali('/rss-a/'), await kali('/rss-b/')], [1, 0], 'peta situs dan RSS punya jatah sendiri');
      await tunggu(1800); assert.equal((await minta('/rss-c/', { tajuk: ahrefs, putus: 1500 })).t['x-dari'], 'node', 'juga yang sudah lewat masa pakainya');
      assert.equal((await minta('/lama-c2/')).t['x-dari'], 'simpanan-basi'); await a.sampai(async () => (await kali('/lama-c2/')) === 1); await Promise.all(s);
    });
    if (LINUX) await uji('perayap yang masih antre tidak menahan pelayan yang ditutup', async () => {
      const r = [1, 2, 3, 4].map((n) => minta(`/lama-e${n}/`, { tajuk: ahrefs }).then((x) => x.status, () => 'putus')); await tunggu(300);
      const mulai = Date.now(); await a.padam(); assert.ok(Date.now() - mulai < 2500, `berhenti dalam ${Date.now() - mulai} ms`); assert.ok(!(await Promise.all(r)).includes('putus'), 'semuanya tetap dijawab');
    });
  }),
  kelompok('pantau', {}, async (a, uji) => {
    const { minta, kali } = a, ASAL = a.PORT + 500; let berita = [{ id: 1, judul: 'a', meta: { dibaca: 1 } }], diminta = 0, token;
    const asal = http.createServer((q, r) => { diminta++; token = q.headers['x-token']; berita[0].meta.dibaca++; r.writeHead(200, { 'Content-Type': 'application/json' }); r.end(JSON.stringify(berita)); }); await new Promise((r) => asal.listen(ASAL, '127.0.0.1', r));
    a.tulis('.token', 'abc\n'); a.atur({ pantau: { alamat: `http://127.0.0.1:${ASAL}/api/berita?n=20`, tajuk: { 'X-Token': '@.token' }, abaikan: ['meta'] } }); await a.nyala();
    const folder = () => join(a.dir, '.next/cache/azzuranext', readdirSync(join(a.dir, '.next/cache/azzuranext')).find((x) => x.length === 12)), sidik = (x) => BigInt('0x' + createHash('sha256').update(JSON.stringify(x)).digest('hex').slice(0, 32)).toString(16);
    // Seolah-olah sumbernya terakhir berubah sejam lalu, supaya uji tidak perlu menunggu.
    const anggap = async (x) => { await a.padam(); writeFileSync(join(folder(), 'pantauan'), `${sidik(x)} ${Math.floor(Date.now() / 1000) - 3600}`); await a.nyala(); };
    await uji('sumber tetap: halaman basi tidak disusun ulang dan Node tidak dibangunkan', async () => {
      await minta('/isr1/'); await tunggu(300); await anggap([{ id: 1, judul: 'a' }]); await tunggu(1500); diminta = 0;
      for (let i = 0; i < 3; i++) { const r = await minta('/isr1/'); assert.equal(nomor(r), 1); assert.match(r.t['x-dari'], /^simpanan/); await tunggu(400); }
      assert.equal(a.nyalaan(), 0, 'Node tidak perlu bangun'); assert.equal(diminta, 1, 'diperiksa paling sering semenit sekali'); assert.equal(token, 'abc');
    });
    await uji('sumber berubah: disusun ulang', async () => {
      await anggap([{ id: 1, judul: 'lain' }]); await minta('/isr1/'); await a.sampai(() => a.nyalaan() === 1); await a.sampai(async () => (await kali('/isr1/')) === 1);
    });
    await uji('sumber mati: kembali ke aturan biasa', async () => {
      await anggap([{ id: 1, judul: 'a' }]); asal.close(); asal.closeAllConnections(); await minta('/isr1/'); await a.sampai(() => /pantauan 127\.0\.0\.1 tidak bisa dibaca/.test(a.log)); await a.sampai(() => a.nyalaan() === 1);
    });
    asal.close(); asal.closeAllConnections();
  }),
  kelompok('bertahan', {}, async (a, uji) => {
    const { minta } = a; await a.nyala(); await minta('/lama/'); await minta('/tetap/');
    await uji('Node mati mendadak: bangun lagi, simpanan tetap melayani', async () => { const { pid } = await a.hitung(); assert.equal((await minta('/mati/')).status, 503); assert.equal((await minta('/lama/')).t['x-dari'], 'simpanan'); assert.notEqual((await a.hitung()).pid, pid); });
    await uji('simpanan bertahan setelah pelayan dinyalakan ulang', async () => {
      await tunggu(300); await a.padam(); if (LINUX) assert.equal(a.proses.exitCode, 0, 'keluar rapi'); await a.nyala();
      assert.equal((await minta('/lama/')).t['x-dari'], 'simpanan'); assert.equal(a.nyalaan(), 0, 'Node tidak perlu bangun');
      assert.equal(readdirSync(join(a.dir, '.next/cache/azzuranext')).filter((x) => x.length === 12).length, 1);
    });
    if (LINUX) await uji('Node sempat menutup diri sebelum pelayan keluar', async () => { await a.padam(); await a.nyala({ PAMIT: '1' }); await minta('/dinamis/'); await a.padam(); assert.ok(readdirSync(a.dir).includes('pamit')); assert.doesNotMatch(a.log, /berhenti sendiri/); });
    if (LINUX) await uji('siaran yang masih terbuka tidak menghalanginya', async () => { rmSync(join(a.dir, 'pamit')); await a.nyala({ PAMIT: '1' }); const s = await a.diam('GET /siaran/ HTTP/1.1\r\nHost: a\r\n\r\n'); await tunggu(500); await a.padam(); s.destroy(); assert.ok(readdirSync(a.dir).includes('pamit')); });
    // Hanya di Windows sambungan keluar dari Node benar-benar menghalangi port-nya dibuka.
    if (!LINUX) await uji('port Node yang keburu dipakai program lain diganti', async () => {
      await a.padam(); await a.nyala({ REBUT: '1' }); const f = join(a.dir, 'port'), r = minta('/dinamis/'), s = net.createServer((x) => x.on('error', () => {})); await a.sampai(() => existsSync(f) && readFileSync(f, 'utf8').endsWith(';'));
      await new Promise((k) => s.listen(0, '127.0.0.1', k)); const p = parseInt(readFileSync(f, 'utf8')), c = net.connect({ port: s.address().port, host: '127.0.0.1', localAddress: '127.0.0.1', localPort: p }); await new Promise((ya, tidak) => c.on('connect', ya).on('error', tidak));
      a.tulis('direbut', ''); assert.equal((await r).status, 200); assert.match(a.log, /EADDRINUSE/); assert.doesNotMatch(a.log, /berhenti sebelum siap/); assert.equal(a.nyalaan(), 1); assert.ok(p >= 20000 && p < 32000); c.destroy(); s.close();
    });
    await uji('build baru tidak memakai simpanan build lama', async () => { await a.padam(); a.tulis('.next/BUILD_ID', 'uji2'); await a.nyala(); assert.equal((await minta('/lama/')).t['x-dari'], 'node'); assert.equal(readdirSync(join(a.dir, '.next/cache/azzuranext')).filter((x) => x.length === 12).length, 1); });
    await uji('BUILD_ID yang sama dengan deploymentId lain juga build baru', async () => {
      const f = '.next/required-server-files.json', { config } = JSON.parse(readFileSync(join(a.dir, f)));
      const dari = async (deploymentId) => { await tunggu(300); await a.padam(); a.tulis(f, { config: { ...config, deploymentId } }); await a.nyala(); return (await minta('/lama/')).t['x-dari']; };
      assert.deepEqual([await dari(''), await dari('satu'), await dari('satu'), await dari('dua')], ['simpanan', 'node', 'simpanan', 'node']);
    });
  }),
  kelompok('tinggal', { serentak: 1 }, async (a, uji) => {
    const { minta } = a; await a.nyala();
    await uji('isi jawaban server data yang sengaja ditinggalkan bukan kegagalan', async () => {
      for (const c of ['pergi', 'batal', 'telat']) assert.match((await minta(`/tinggal/${c}/`)).teks, /ragu false/, c);
      // batas waktunya lewat selagi halaman lain, yang tidak menunggunya, sedang disusun
      await minta('/lambat-lain/'); assert.equal((await a.hitung()).ragu, false);
    });
    await uji('batas waktu yang lewat di tengah isi tetap kegagalan', async () => assert.match((await minta('/tinggal/waktu/')).teks, /ragu true/));
    await uji('halaman ISR yang menjadi khusus pemintanya langsung disusun untuk peminta itu', async () => {
      const j = '/jadi-dinamis/'; assert.match((await minta(j)).teks, /untuk semua/); await tunggu(2100); const m = Date.now();
      assert.match((await minta(j + '?q=mobil', { tajuk: { cookie: 'nama=budi' } })).teks, /untuk nama=budi \/jadi-dinamis\/\?q=mobil/); assert.ok(Date.now() - m < 2000, `${Date.now() - m} ms`); assert.match((await minta(j)).teks, /untuk tamu/); assert.equal(await a.kali(j), 4);
    });
  }),
  ...[['sebagian', { cacheComponents: true }, 'bawaan'], ['simpanan sendiri', { cacheHandler: '../simpanan-saya.mjs' }, 'punya']].map(([nama, ubah, asal]) => kelompok(nama, {}, async (a, uji) => {
    const { minta } = a, f = '.next/required-server-files.json', c = JSON.parse(readFileSync(join(a.dir, f), 'utf8')); Object.assign(c.config, ubah); a.tulis(f, c);
    a.tulis('node_modules/next/dist/server/lib/incremental-cache/file-system-cache.js', `exports.default = class { constructor(o) { this.o = o; } async revalidateTag(t) { globalThis.tagTerakhir = ['bawaan', t]; } };`);
    a.tulis('simpanan-saya.mjs', `let satu; export default class { constructor(o) { if (satu) return satu; satu = this; this.o = o; } async revalidateTag(t) { globalThis.tagTerakhir = ['punya', t]; } }`); await a.nyala();
    await uji('simpanan aplikasi tidak diganti, tetapi revalidateTag-nya langsung terlihat', async () => {
      await minta('/lama/'); assert.equal((await a.hitung()).flush, asal === 'bawaan'); assert.deepEqual(JSON.parse((await minta('/revalidasi/')).teks), { tag: [asal, ['t']], o: { a: 1 }, sama: asal === 'punya' });
      if (LINUX) { await tunggu(100); const r = await minta('/lama/'); assert.deepEqual([nomor(r), r.t['x-dari']], [2, 'node']); }
    });
  })),
  kelompok('datar', {}, async (a, uji) => {
    const { minta } = a, f = '.next/required-server-files.json', c = JSON.parse(readFileSync(join(a.dir, f), 'utf8')); c.config.trailingSlash = false; a.tulis(f, c);
    a.tulis('.next/routes-manifest.json', { redirects: [], headers: [{ source: '/(.*)' }], rewrites: { beforeFiles: [], afterFiles: [], fallback: [] } }); a.tulis('.next/prerender-manifest.json', { routes: {}, dynamicRoutes: { '/[slug]': { dataRoute: '/[slug].rsc' } } }); a.tulis('public/potong.mp4', 'x'); await a.nyala();
    await uji('berkas di public bukan halaman ISR walau cocok dengan rutenya', async () => { assert.equal((await minta('/potong.mp4', { tajuk: { range: 'bytes=0-9' } })).status, 206); await minta('/lama1?a=1'); assert.equal((await a.hitung()).terakhir['/lama1'].url, '/lama1'); });
  }),
  kelompok('tidur', { tidur: 1, tunda: 2 }, async (a, uji) => {
    const { minta } = a; await a.nyala();
    await uji('Node ditidurkan saat sepi, lalu dibangunkan sekali untuk beberapa halaman basi', async () => {
      await Promise.all(['/isr1/', '/isr2/', '/isr3/'].map((j) => minta(j))); assert.equal(a.nyalaan(), 1); await a.sampai(() => /ditidurkan/.test(a.log)); await tunggu(1100);
      const m = Date.now(), r = await Promise.all(['/isr1/', '/isr2/', '/isr3/'].map((j) => minta(j))); assert.ok(r.every((x) => x.t['x-dari'] === 'simpanan-basi')); assert.ok(Date.now() - m < 300, 'tidak menunggu Node'); assert.equal(a.nyalaan(), 1, 'ditunda dulu');
      await a.sampai(() => a.nyalaan() === 2); await tunggu(600); assert.ok((await Promise.all(['/isr1/', '/isr2/', '/isr3/'].map((j) => minta(j)))).every((x) => nomor(x) === 1 && x.t['x-dari'].startsWith('simpanan'))); assert.equal(a.nyalaan(), 2);
    });
    await uji('pengunjung yang pergi sebelum dijawab tidak membuat Node terjaga terus', async () => { const n = () => (a.log.match(/ditidurkan/g) || []).length, awal = n(); await minta('/dalam/x/'); for (const j of ['/macet/', '/dalam/lambat/']) await minta(j, { putus: 200, tajuk: { authorization: 'x' } }); await a.sampai(() => n() > awal); });
  }),
  kelompok('pelan', { serentak: 2 }, async (a, uji) => {
    const { minta } = a; await a.nyala(); await a.hitung();
    const cepat = async (batas) => { const m = Date.now(); assert.equal((await minta('/dinamis/')).status, 200); assert.ok(Date.now() - m < batas, `${Date.now() - m} ms`); };
    await uji('pengirim formulir yang lambat tidak menahan yang lain', async () => { const s = await Promise.all([1, 2, 3, 4].map(() => a.diam('POST /kirim/ HTTP/1.1\r\nHost: a\r\nContent-Length: 100\r\n\r\nseparuh'))); await tunggu(300); await cepat(1500); s.forEach((x) => x.destroy()); await tunggu(200); assert.match((await minta('/kirim/', { cara: 'POST', badan: 'abc' })).teks, /terima 3 abc/); });
    await uji('formulir kecil tidak antre di belakang unggahan yang lambat atau bot', async () => {
      const s = await Promise.all([1, 2].map(() => a.diam('POST /kirim/ HTTP/1.1\r\nHost: a\r\nUser-Agent: python-requests/2\r\nContent-Length: 1000000\r\n\r\nseparuh'))); await tunggu(300); const m = Date.now();
      assert.match((await minta('/kirim/', { cara: 'POST', badan: 'nama=budi' })).teks, /terima 9 nama/); assert.ok(Date.now() - m < 1500, `${Date.now() - m} ms`); s.forEach((x) => x.destroy());
    });
    await uji('siaran langsung tidak menahan izin', async () => { const s = await Promise.all([1, 2, 3].map(() => a.diam('GET /siaran/ HTTP/1.1\r\nHost: a\r\n\r\n'))); await tunggu(300); await cepat(1500); s.forEach((x) => x.destroy()); });
    await uji('halaman yang datanya masih disusun Node tetap memakai izinnya', async () => { await a.sampai(async () => (await a.hitung()).jalan === 0); const r = await Promise.all([1, 2, 3, 4].map((i) => minta(`/data-lambat/11000/${i}/`, { batas: 30000 }))); assert.ok(r.every((x) => /kerangka.*data/s.test(x.teks))); assert.equal((await a.hitung()).puncak, 3, 'tiga siaran tadi, sesudahnya tidak pernah lebih dari dua'); });
    await uji('pembaca jawaban besar yang berhenti membaca tidak menahan yang lain', async () => { const s = await Promise.all([1, 2].map(() => a.diam('GET /besar/ HTTP/1.1\r\nHost: a\r\n\r\n'))); await tunggu(300); await cepat(11500); await cepat(1000); s.forEach((x) => x.destroy()); assert.equal(a.nyalaan(), 1); });
  }),
  kelompok('menyala', {}, async (a, uji) => {
    const { minta } = a; await a.nyala({ LAMA_NYALA: '600' });
    await uji('banyak permintaan saat Node masih menyala', async () => { const r = await Promise.all(Array.from({ length: 30 }, (_, i) => minta(`/dinamis/?n=${i}`))); assert.ok(r.every((x) => x.status === 200)); assert.equal(a.nyalaan(), 1); });
    await uji('Node yang gagal menyala tidak dicoba terus-menerus', async () => { await minta('/lama/'); await tunggu(200); await a.padam(); await a.nyala({ GAGAL_NYALA: '1' }); const r = await Promise.all(Array.from({ length: 5 }, () => minta('/dinamis/'))); assert.ok(r.every((x) => x.status === 503)); assert.equal((await minta('/lama/')).status, 200, 'yang tersimpan tetap jalan'); assert.ok((a.log.match(/sebelum siap/g) || []).length <= 2, a.log); });
    await uji('setelan yang salah ditolak dengan jelas', async () => {
      await a.padam(); for (const [x, pola] of [[{ simpann: 1 }, /simpann.*tidak dikenal/], [{ teruskan: { '/a/': 'bukan-url' } }, /alamat server/], [{ teruskan: { '/a/': 'http://192.0.2.1/b' } }, /diakhiri/], [{ simpan: { '/a/': 0 } }, /1 sampai 86400/], [{ pantau: { alamat: 'contoh' } }, /alamat lengkap/], [{ pantau: { alamat: 'http://192.0.2.1/', tajuk: { a: '@tidak-ada' } } }, /tidak-ada/]]) { a.atur(x); let l = ''; const p = spawn(BINER, [a.dir], { env: { ...process.env, PORT: a.PORT } }); p.stderr.on('data', (d) => { l += d; }); const k = await new Promise((r) => p.on('close', r)); assert.notEqual(k, 0); assert.match(l, pola); }
    });
  }),
  // Handler simpanan untuk Next, diuji langsung dengan kelas dasar palsu.
  kelompok('ingat', {}, async (a, uji) => {
    a.tulis('node_modules/next/dist/server/lib/incremental-cache/file-system-cache.js', `exports.default = class { constructor(o) { this.o = o; } async get(k) { return { dariBuild: k }; } async revalidateTag(t) { globalThis.tagTerakhir = t; } };`);
    a.tulis('.next/prerender-manifest.json', { routes: { '/': { initialRevalidateSeconds: 60 }, '/tetap': { initialRevalidateSeconds: false } } });
    copyFileSync(new URL('../src/ingat.cjs', import.meta.url), join(a.dir, 'ingat.cjs'));
    a.tulis('coba.cjs', `
      const assert = require('node:assert/strict'), tunda = (ms) => new Promise((r) => setTimeout(r, ms)); let sinyal = 0; process.kill = (p, s) => { sinyal++; };
      const K = require('./ingat.cjs'), c = new K({ maxMemoryCacheSize: 5 }), H = { kind: 'APP_PAGE' }, F = { kind: 'FETCH' }, kunci = (j) => '/route-cache/APP_PAGE/abc/$' + j;
      (async () => {
        assert.deepEqual([c.o.flushToDisk, c.o.maxMemoryCacheSize], [false, 0]); if (process.env.USANG) return assert.equal(await c.get(kunci('/tetap'), H), null, 'direvalidasi sebelum Node dinyalakan ulang');
        assert.equal(await c.get(kunci('/index'), H), null, 'halaman ISR bawaan build tidak dipakai');
        assert.deepEqual(await c.get(kunci('/tetap'), H), { dariBuild: kunci('/tetap') }); assert.deepEqual(await c.get('/tetap', H), { dariBuild: '/tetap' }, 'bentuk kunci Next lama');
        assert.ok(await c.get(kunci('/x'), { ...H, isFallback: true }));
        const v = { kind: 'APP_PAGE', html: 'a', rscData: Buffer.alloc(10), segmentData: new Map([['/_tree', Buffer.alloc(5)]]) };
        await c.set(kunci('/index'), v, { cacheControl: { revalidate: 1 } }); assert.equal((await c.get(kunci('/index'), H)).value, v, 'ragam RSC berbagi satu susunan');
        await tunda(1100); assert.equal(await c.get(kunci('/index'), H), null, 'lewat umur disusun ulang');
        const f = { kind: 'FETCH', data: { body: 'x' }, revalidate: 1 }; await c.set('f', f, { fetchCache: true }); await tunda(1100); assert.equal(await new K({}).get('f', F), null, 'hasil fetch yang lewat umur diambil baru'); await c.set('f', f, { fetchCache: true }); assert.equal((await new K({}).get('f', { ...F, revalidate: 60 })).value, f, 'dibagi antar-objek');
        for (let i = 0; i < 40; i++) await c.set('b' + i, { kind: 'FETCH', data: { body: 'x'.repeat(1 << 18) } }, { fetchCache: true });
        let n = 0; for (let i = 0; i < 40; i++) if (await c.get('b' + i, F)) n++; assert.ok(n >= 6 && n <= 8, 'terbatas 2 MB: ' + n);
        await c.set('raksasa', { kind: 'FETCH', data: { body: 'x'.repeat(3 << 20) } }, { fetchCache: true }); assert.equal(await c.get('raksasa', F), null); await c.set('b39', null, {}); assert.equal(await c.get('b39', F), null);
        globalThis.__aznJalan = { ragu: () => true, ada: () => true }; const g = { kind: 'FETCH', data: { body: 'x', url: 'http://192.0.2.1/' } };
        await c.set(kunci('/y'), v, {}); assert.equal(await c.get(kunci('/y'), H), null, 'yang disusun selagi server data gagal tidak diingat'); await c.set('u', f, { fetchCache: true }); assert.equal(await c.get('u', F), null); await c.set('g', g, { fetchCache: true }); assert.equal((await c.get('g', F)).value, g);
        assert.ok(await c.get(kunci('/_not-found'), H)); globalThis.__aznJalan = undefined; assert.equal(await c.get(kunci('/_not-found'), H), null);
        await c.revalidateTag(['a']); assert.equal(await c.get('b38', F), null); assert.equal(await c.get(kunci('/tetap'), H), null, 'isi build sudah usang'); assert.deepEqual(globalThis.tagTerakhir, ['a']); assert.equal(sinyal, process.platform === 'win32' ? 0 : 1);
      })().catch((e) => { console.error(e); process.exit(1); });`);
    const jalan = (env) => new Promise((ya, tidak) => { let l = ''; const p = spawn(process.execPath, [join(a.dir, 'coba.cjs')], { env: { ...process.env, AZN_AKAR: a.dir, AZN_DIST: '.next', AZN_KODE: join(a.dir, 'simpanan/kode'), ...env } }); p.stderr.on('data', (d) => { l += d; }); p.on('close', (k) => (k ? tidak(new Error(l)) : ya())); });
    a.tulis('simpanan/tanda', '0 1000'); await uji('handler simpanan Next', () => jalan({}));
    a.tulis('simpanan/tanda', `0 ${Math.floor(Date.now() / 1000) + 9}`); await uji('revalidatePath tidak lupa setelah Node dinyalakan ulang', () => jalan({ USANG: '1' }));
  }),
  // Pemuat modul hemat, dijalankan langsung beberapa kali dengan modul palsu.
  kelompok('muat', {}, async (a, uji) => {
    const N = 'node_modules/next/dist/', K = 'kode/paket', salin = (f) => copyFileSync(new URL('../src/' + f, import.meta.url), join(a.dir, f)), BESAR = `// ${'x'.repeat(120000)}\n`;
    for (const f of ['muat.cjs', 'tambal.cjs']) salin(f);
    a.tulis('node_modules/next/package.json', { name: 'next', version: '16.9.9', main: 'index.js' });
    a.tulis(N + 'server/besar.js', "exports.huruf = 'a – \\\\– “b” 😀'; exports.susul = () => import('./susul.mjs'); exports.di = [__filename === module.filename, require.resolve('./dalam.js') === __dirname + require('node:path').sep + 'dalam.js', this === exports];" + BESAR);
    a.tulis(N + 'server/dalam.js', 'exports.n = 1;'); a.tulis(N + 'server/susul.mjs', 'export default 7;'); a.tulis(N + 'server/rusak.js', 'exports.a = ;'); a.tulis(N + 'server/esm.js', 'export default 5;');
    a.tulis(N + 'trace.js', "globalThis.dimuat = (globalThis.dimuat || 0) + 1; exports.__esModule = true; exports.jejak = () => 'ok';");
    a.tulis('node_modules/lain/index.js', 'module.exports = String.raw`é–\\u`;');
    a.tulis('coba.cjs', `
      const Modul = require('node:module'), path = require('node:path'), p = new Modul(__dirname + '/server.js'), S = path.sep; p.filename = path.join(__dirname, 'server.js'); p.paths = Modul._nodeModulePaths(__dirname);
      const terpasang = [], tambal = { versi: 'uji', pasang: (isi, f) => (f.endsWith('dalam.js') ? [isi.replace('1', '2'), ['coba']] : [isi, []]), sudah: (d) => terpasang.push(...d) };
      const catat = require('./muat.cjs')({ akar: p, dist: path.join(__dirname, '.next') + S, next: path.join(__dirname, 'node_modules/next/dist') + S, kode: path.join(__dirname, 'kode'), tambal });
      const b = p.require('next/dist/server/besar.js'), dari = b && Modul._cache[path.join(__dirname, 'node_modules/next/dist/server/besar.js')], t = dari.require('../trace'), awal = globalThis.dimuat ?? 0;
      let galat = ''; try { dari.require('./rusak.js'); } catch (e) { galat = e.name; }
      b.susul().then((s) => { const h = { huruf: b.huruf, di: b.di, susul: s.default, dalam: dari.require('./dalam').n, esm: dari.require('./esm.js').default, lain: p.require('lain'), galat, tunda: [awal, t.__esModule, globalThis.dimuat ?? 0, t.jejak(), 'jejak' in t, Object.keys(t).includes('jejak'), globalThis.dimuat], terpasang }; catat(); console.log(JSON.stringify(h)); });`);
    const jalan = () => new Promise((ya) => { let l = ''; const p = spawn(process.execPath, [join(a.dir, 'coba.cjs')]); for (const s of [p.stdout, p.stderr]) s.on('data', (d) => { l += d; }); p.on('close', () => ya(l.trim())); });
    const harap = (dari) => JSON.stringify({ huruf: 'a – \\– “b” 😀', di: [true, true, true], susul: 7, dalam: 2, esm: 5, lain: 'é–\\u', galat: 'SyntaxError', tunda: [0, true, 0, 'ok', true, true, 1], terpasang: dari ? ['coba'] : [] });
    const paket = () => statSync(join(a.dir, K)).mtimeMs, rusakkan = (f) => { const b = readFileSync(join(a.dir, K)); writeFileSync(join(a.dir, K), f(b)); };
    await uji('modul dimuat seperti biasa, lalu dari paketnya', async () => {
      assert.equal(await jalan(), harap(false)); const m = paket(); assert.equal(await jalan(), harap(true)); assert.equal(paket(), m, 'paket yang lengkap tidak ditulis ulang');
    });
    await uji('paket yang rusak atau tertinggal tidak dipakai', async () => {
      rusakkan((b) => b.fill(0, 0, b.length >> 1)); assert.equal(await jalan(), harap(true), 'hanya yang rusak dimuat dari berkasnya'); assert.equal(await jalan(), harap(true));
      rusakkan((b) => b.subarray(0, 5000)); assert.equal(await jalan(), harap(false), 'terpotong'); assert.equal(await jalan(), harap(true));
      a.tulis(N + 'server/susul.mjs', 'export default 8;'); a.tulis('node_modules/lain/index.js', "module.exports = 'baru';"); a.tulis(N + 'server/dalam.js', 'exports.n = 1000;');
      const h = JSON.parse(await jalan()); assert.deepEqual([h.susul, h.lain, h.dalam], [8, 'baru', 2000]);
      a.tulis('node_modules/next/package.json', { name: 'next', version: '17.0.0', main: 'index.js' }); assert.deepEqual(JSON.parse(await jalan()).tunda, [1, true, 1, 'ok', true, true, 1], 'versi lain tidak ditunda');
    });
  }),
  // Tambalan Next: pola yang cocok diganti, yang tidak cocok dibiarkan, dan pengganti fungsi bawaan harus menjawab sama.
  kelompok('tambal', {}, async (a, uji) => {
    copyFileSync(new URL('../src/tambal.cjs', import.meta.url), join(a.dir, 'tambal.cjs'));
    a.tulis('coba.cjs', `
      const assert = require('node:assert/strict'), { tambal, bawaan } = require('./tambal.cjs'), T = tambal({ require }), log = []; console.log = (...x) => log.push(x.join(' '));
      const F = '/x/next/dist/server/lib/incremental-cache/index.js', isi = 'hasCustomCacheHandler; const itemSize = JSON.stringify(data).length;\\n if (ctx.fetchCache && itemSize > 2 * 1024) {} return crypto1.createHash("sha256").update(s).digest("hex")';
      assert.deepEqual(T.pasang(isi, F), [isi.replace('JSON.stringify(data).length', '(this.hasCustomCacheHandler ? 0 : JSON.stringify(data).length)').replace(/return .*/, 'return __azn.sidik(s)'), ['ukuran', 'sidik']]);
      assert.deepEqual(T.pasang(isi, '/x/lain.js'), [isi, []]); assert.equal(log.length, 0);
      assert.deepEqual(T.pasang('hasCustomCacheHandler', F), ['hasCustomCacheHandler', ['!ukuran', '!sidik']]); assert.equal(log.length, 2); assert.equal(JSON.stringify({ kind: 'APP_PAGE', rscData: 1 }), '', 'cadangan ukuran'); assert.equal(JSON.stringify({ kind: 'FETCH' }), '{"kind":"FETCH"}');
      for (const s of ['abc', 'é'.repeat(5000)]) assert.equal(__azn.sidik(s), require('node:crypto').createHash('sha256').update(s).digest('hex'));
      const asli = structuredClone, tgl = Object.fromEntries(['toLocaleDateString', 'toLocaleTimeString', 'toLocaleString'].map((k) => [k, Date.prototype[k]])); bawaan(); assert.notEqual(structuredClone, asli);
      const pola = { a: [1, { b: null, c: undefined, d: -0 }], e: 'x', f: { g: [] } }; pola.diri = pola; pola.f.lagi = pola.a;
      for (const x of [pola, [], 5, 'teks', null, new Date(5), new Map([[1, { a: 1 }]]), new Uint8Array([1, 2]), Object.assign([1], { x: 2 }), [, 1], /a/g]) { const y = structuredClone(x); assert.deepStrictEqual(y, asli(x)); if (x && typeof x === 'object') assert.notEqual(y, x); }
      const k = structuredClone(pola); assert.equal(k.f.lagi, k.a); assert.equal(k.diri, k);
      for (const x of [() => 1, { a: Symbol('x') }, { f() {} }]) assert.throws(() => structuredClone(x), { name: 'DataCloneError' });
      const d = new Date('2020-01-02T03:04:05Z'), coba = (f, o) => { try { return f.apply(d, o); } catch (e) { return e.name; } };
      for (const k of Object.keys(tgl)) for (const o of [[], ['id-ID'], ['id-ID', { day: 'numeric', month: 'long', year: 'numeric' }], ['id-ID', { hour: '2-digit', minute: '2-digit' }], ['en-US', { dateStyle: 'full' }], ['id-ID', { timeZone: 'Asia/Jakarta' }], [undefined, { weekday: 'long' }]]) for (let i = 0; i < 2; i++) assert.equal(coba(d[k], o), coba(tgl[k], o), k + JSON.stringify(o));
      assert.equal(new Date(NaN).toLocaleDateString('id-ID', { day: 'numeric' }), 'Invalid Date'); assert.throws(() => d.toLocaleDateString('bukan bahasa', { day: 'numeric' }), RangeError);
      (async () => {
        const isi = Buffer.from('{"a":"é–"}'), D = { headers: { 'content-type': 'application/json', 'x-a': '1' }, status: 200, url: 'http://192.0.2.1/a', azn: { isi, ascii: false }, body: isi.toString('base64') }, r = () => __azn.jawab(D);
        assert.deepEqual(await r().json(), { a: 'é–' }); assert.equal(await r().text(), isi.toString()); assert.ok(r() instanceof Response); assert.deepEqual([r().status, r().ok, r().headers.get('x-a'), r().url, r().bodyUsed, r().type], [200, true, '1', D.url, false, 'default']);
        assert.deepEqual(Buffer.from(await r().arrayBuffer()), isi); assert.deepEqual(await r().clone().json(), { a: 'é–' }); const x = r(); await x.text(); assert.equal(x.bodyUsed, true); await assert.rejects(x.json(), TypeError); await assert.rejects(x.text(), TypeError);
        const y = r(); assert.equal((await new Response(y.body).text()), isi.toString()); const s = __azn.jawab({ headers: {}, status: 201, body: isi.toString('base64') }); assert.equal(s.status, 201); assert.equal(await s.text(), isi.toString());
      })().catch((e) => { console.error(e); process.exit(1); });`);
    await uji('tambalan Next', () => new Promise((ya, tidak) => { let l = ''; const p = spawn(process.execPath, [join(a.dir, 'coba.cjs')]); p.stderr.on('data', (d) => { l += d; }); p.on('close', (k) => (k ? tidak(new Error(l)) : ya())); }));
  }),
  kelompok('polos', { tambal: false }, async (a, uji) => {
    await a.nyala(); await uji('semua tambalan bisa dimatikan', async () => { assert.equal((await a.minta('/isr1/')).status, 200); assert.equal((await a.hitung()).compress, false); });
  }),
];
await Promise.all(semua);
console.log(`${lulus} lulus, ${gagal} gagal`); process.exit(gagal ? 1 : 0);
