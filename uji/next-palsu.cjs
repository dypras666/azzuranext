// Meniru bagian next/dist/server/lib/start-server yang dipakai azzuranext, dengan halaman yang perilakunya bisa ditebak.
const http = require('node:http'), net = require('node:net'), fs = require('node:fs');
const hitung = {}, terakhir = {};
let tumpang, tinggal, jalan = 0, puncak = 0;
const VARY = 'rsc, next-router-state-tree, next-router-prefetch, next-router-segment-prefetch';
const isr = (d = 1) => ({ 'x-nextjs-cache': 'MISS', 'x-nextjs-prerender': '1', 'x-nextjs-stale-time': '300', 'Cache-Control': `s-maxage=${d}, stale-while-revalidate=100000`, Vary: VARY, 'Content-Type': 'text/html; charset=utf-8', 'X-Powered-By': 'Next.js' });
const dinamis = { 'Cache-Control': 'private, no-cache, no-store, max-age=0, must-revalidate', Vary: VARY, 'Content-Type': 'text/html; charset=utf-8' };
const isi = (s) => `<!doctype html><p>${s}</p>` + '<i>panjang</i>'.repeat(300);
const tunggu = (ms) => new Promise((r) => setTimeout(r, ms));
// server data yang mati, dan yang sambungannya putus di tengah jawaban 200
const mati = () => fetch('http://127.0.0.1:1/').catch(() => {});
const putus = () => new Promise((ya) => { const s = net.createServer((x) => { x.on('error', () => {}); x.once('data', () => { x.write('HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n[1,2'); setTimeout(() => x.destroy(), 20); }); }).listen(0, '127.0.0.1', () => fetch(`http://127.0.0.1:${s.address().port}/`).then((r) => r.json()).catch(() => {}).then(() => { s.close(); ya(); })); });
// server data yang isinya tidak pernah selesai, dan macam-macam cara meninggalkannya
const tinggalkan = async (cara) => {
  const s = net.createServer((x) => { x.on('error', () => {}); x.once('data', () => x.write('HTTP/1.1 200 OK\r\nContent-Length: 9000000\r\n\r\n' + 'x'.repeat(1e6))); });
  await new Promise((r) => s.listen(0, '127.0.0.1', r)); setTimeout(() => s.close(), 1000).unref();
  const c = new AbortController(), r = await fetch(`http://127.0.0.1:${s.address().port}/`, { signal: cara === 'waktu' || cara === 'telat' ? AbortSignal.timeout(200) : c.signal });
  if (cara === 'pergi') c.abort(Object.assign(new Error(), { name: 'ResponseAborted' }));
  if (cara === 'batal') await r.body.cancel('tidak perlu');
  if (cara === 'waktu') await r.text().catch(() => {});
  if (cara === 'pergi' || cara === 'batal') await tunggu(50);
};
// di Windows anak tidak ikut mati saat induknya dihentikan paksa
setInterval(() => { try { process.kill(process.ppid, 0); } catch { process.exit(0); } }, 300).unref();
exports.startServer = async ({ port, hostname, config }) => {
  if (process.env.GAGAL_NYALA) process.exit(3);
  // seperti Next: baru berhenti setelah semua sambungan putus
  if (process.env.PAMIT) process.on('SIGTERM', () => pelayan.close(() => setTimeout(() => { fs.writeFileSync('pamit', ''); process.exit(143); }, 400)));
  await tunggu(+process.env.LAMA_NYALA || 0);
  // memberi waktu ke penguji untuk memakai port-nya lebih dulu
  if (process.env.REBUT && !fs.existsSync('direbut')) { fs.writeFileSync('port', `${port};`); while (!fs.existsSync('direbut')) await tunggu(20); }
  const pelayan = http.createServer(async (q, r) => {
    const j = q.url.split('?')[0], n = hitung[j] = (hitung[j] || 0) + 1;
    terakhir[j] = { tajuk: q.headers, url: q.url, cara: q.method };
    if (/^\/(data-lambat|siaran|macet)/.test(j)) { puncak = Math.max(puncak, ++jalan); r.once('close', () => jalan--); }
    const jawab = (status, t, b) => { r.writeHead(status, t); r.end(b); };
    if (j === '/__hitung/') return jawab(200, { ...dinamis, 'Content-Type': 'application/json' }, JSON.stringify({ hitung, terakhir, jalan, puncak, ragu: globalThis.__aznJalan?.ragu(), pantauan: process.env.PANTAUAN, pid: process.pid, compress: config.compress, flush: config.experimental.isrFlushToDisk, sebelum: globalThis.sebelumJalan, dariAtur: process.env.DARI_ATUR }));
    if (j === '/' || j.startsWith('/isr')) return jawab(200, isr(), isi(`isr ${n}`));
    // data yang sama datang dengan urutan lain: nomor dan urutan baris RSC bergeser, isinya tidak
    if (j.includes('/urut/')) { const b = n % 2 ? '1:["$","p",null,{"children":"$L2"}]\n2:"isi"\n' : '1:"isi"\n2:["$","p",null,{"children":"$L1"}]\n'; return jawab(200, isr(), isi(n < 4 ? 'tetap' : 'berubah') + `<script>self.__next_f.push(${JSON.stringify([1, b])})</script>`); }
    // dua permintaan ke halaman yang sama digabung Next, padahal server datanya sudah gagal sebelum yang kedua datang
    if (j === '/ragu-ditinggal/') { await (tinggal ??= mati().then(() => tunggu(900))); return jawab(200, isr(), isi(`salah ${n}`)); }
    if (j === '/ragu-tumpang/') { await (tumpang ??= mati().then(() => tunggu(400))); return jawab(200, { ...isr(), ...(q.headers.rsc ? { 'Content-Type': 'text/x-component' } : {}) }, isi(`salah ${n}`)); }
    if (/^\/(\d{4}\/.*)?ragu/.test(j)) { const gagal = j.endsWith('ragu-selalu/') || n > 1; if (gagal) await (j.includes('putus') ? putus() : mati()); return jawab(200, isr(), isi(gagal ? `salah ${n}` : 'bagus 1')); }
    if (/^\/(\d{4}\/.*)?lambat/.test(j)) { await tunggu(500); return jawab(200, isr(100), isi(`lambat ${n}`)); }
    if (j.startsWith('/tinggal/')) { await tinggalkan(j.split('/')[2]); return jawab(200, dinamis, `ragu ${globalThis.__aznJalan.ragu()}`); }
    if (j === '/jadi-dinamis/') return n === 1 ? jawab(200, { ...isr(), 'Cache-Control': 's-maxage=1' }, isi('untuk semua')) : jawab(200, dinamis, isi(`untuk ${q.headers.cookie || 'tamu'} ${q.url}`));
    if (j === '/revalidasi/') { const { default: K } = await import(require('node:url').pathToFileURL(config.cacheHandler).href), k = new K({ a: 1 }); await k.revalidateTag(['t']); return jawab(200, dinamis, JSON.stringify({ tag: globalThis.tagTerakhir, o: k.o, sama: new K({ a: 1 }).revalidateTag === k.revalidateTag })); }
    if (j === '/terbit/') return n === 1 ? jawab(404, isr(), isi('belum ada')) : jawab(200, isr(), isi('sudah terbit'));
    if (j === '/pindah/') return jawab(308, { ...isr(), Location: n === 1 ? '/a/' : '/b/' }, 'pindah');
    if (/^\/\d{4}\//.test(j)) return jawab(200, { ...isr(), ...(q.headers.rsc ? { 'Content-Type': 'text/x-component' } : {}) }, isi(j.includes('/sama') ? 'sama ' + (/Bingbot/.test(q.headers['user-agent']) ? 'lengkap' : 'mengalir') : `arsip ${n}`));
    if (j === '/robots.txt' || j === '/peta.xml') return jawab(200, { 'Content-Type': 'text/plain', 'Cache-Control': 'public, max-age=0, must-revalidate', 'x-nextjs-cache': 'HIT', Vary: VARY }, `robots ${n}`);
    if (j === '/rss-mati/' && process.env.DATA_MATI) return jawab(500, dinamis, 'server data mati');
    if (j.startsWith('/rss')) return jawab(200, { 'Content-Type': 'application/xml', 'Cache-Control': 's-maxage=100' }, `<a>${q.headers['x-forwarded-host'] || q.headers.host} ${n}</a>`);
    if (j === '/potong/' || j === '/potong.mp4') return q.headers.range ? jawab(206, { 'Content-Type': 'video/mp4', 'Cache-Control': 's-maxage=100', 'Content-Range': 'bytes 0-9/4000' }, 'x'.repeat(10)) : jawab(200, { 'Content-Type': 'video/mp4', 'Cache-Control': 's-maxage=100' }, 'x'.repeat(4000));
    if (j === '/tetap/') return jawab(200, isr(), isi('selalu sama'));
    if (j.startsWith('/lama')) return jawab(200, isr(1000), isi(`lama ${n}`));
    if (j === '/macet/') return tunggu(1e6);
    // kerangkanya langsung keluar, datanya menyusul
    if (j.startsWith('/data-lambat/')) { r.writeHead(200, dinamis); r.write(isi('kerangka')); await tunggu(+j.split('/')[2] || 1000); return r.end(isi('data')); }
    if (j === '/siaran/') { r.writeHead(200, { ...dinamis, 'Content-Type': 'text/event-stream' }); return r.write('data: 1\n\n'); }
    if (j === '/gagal-ambil/') { await mati(); return jawab(200, dinamis, isi('gagal')); }
    if (j === '/dinamis/' || j.startsWith('/paksa/')) return jawab(200, dinamis, isi(`dinamis ${n} ${q.headers.cookie || 'tanpa cookie'}`));
    if (j === '/cookie/') return jawab(200, { ...isr(100), 'Set-Cookie': 'a=1' }, isi(`cookie ${n}`));
    if (j === '/vary/') return jawab(200, { ...isr(100), Vary: 'Cookie' }, isi(`vary ${n}`));
    if (j === '/dinamis-lambat/') { await tunggu(400); return jawab(200, dinamis, isi(`lambat ${n}`)); }
    if (j === '/rusak/') return n === 1 ? jawab(200, isr(), isi('masih bagus')) : jawab(500, dinamis, 'rusak');
    if (j === '/salah-minta/') return n === 2 ? jawab(431, dinamis, 'tajuk terlalu panjang') : jawab(200, isr(), isi(`utuh ${n}`));
    if (j === '/dihapus/') return n === 1 ? jawab(200, isr(), isi('masih ada')) : jawab(404, dinamis, isi('tidak ada'));
    if (j === '/besar/') { r.writeHead(200, isr(100)); for (let i = 0; i < 10; i++) if (!r.write(Buffer.alloc(1 << 20, 97 + i))) await new Promise((k) => r.once('drain', k)); return r.end(); }
    if (j === '/putus/') { r.writeHead(200, { ...isr(100), 'Content-Length': 5000 }); r.write('separuh'); await tunggu(50); return r.destroy(); }
    if (j === '/alir/') { r.writeHead(200, dinamis); r.write(isi('potongan awal')); await tunggu(700); return r.end(isi('potongan akhir')); }
    if (j === '/_next/image/') return jawab(200, { 'Content-Type': (q.headers.accept || '').includes('image/webp') ? 'image/webp' : 'image/jpeg', 'Cache-Control': 'public, max-age=1000, must-revalidate', Vary: 'Accept', ETag: '"gambar"' }, Buffer.alloc(3000, n));
    if (j === '/tolak/') return jawab(413, dinamis, 'terlalu besar');
    if (j === '/mati/') { r.destroy(); process.exit(1); }
    if (j === '/kirim/') { let b = ''; try { for await (const c of q) b += c; } catch { return; } return jawab(201, dinamis, `terima ${b.length} ${b.slice(0, 20)}`); }
    if (q.headers.rsc) return jawab(200, { ...isr(1), 'Content-Type': 'text/x-component' }, `rsc ${n}`.padEnd(2000, '.'));
    return jawab(404, dinamis, isi('tidak ketemu'));
  });
  pelayan.listen(port, hostname);
};
