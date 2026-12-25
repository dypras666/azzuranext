// Dibuat oleh azzuranext setiap kali mulai. Pemuat modul yang lebih hemat daripada bawaan Node:
// bagian Next.js yang tidak dipakai saat melayani tidak ikut dimuat, dan modul yang dipakai dibaca dari satu berkas berisi sumber dan kode jadinya.
'use strict';
const Modul = require('node:module'), fs = require('node:fs'), path = require('node:path'), vm = require('node:vm'), v8 = require('node:v8'), { crc32 } = require('node:zlib'), S = path.sep;

// Dimuat Next.js setiap kali menyala, padahal gunanya untuk memeriksa setelan, membangun aplikasi, atau lingkungan edge.
// Modul yang memintanya diberi wakil. Isinya baru dimuat kalau wakil itu benar-benar disentuh, jadi perilakunya tetap sama.
const TUNDA = `server/config-schema server/web/adapter shared/lib/zod server/serve-static server/web/spec-extension/request server/patch-error-inspect
  compiled/compression build/next-config-ts/transpile-config trace server/stream-utils/node-web-streams-helper lib/load-custom-routes
  server/normalizers/built/pages/pages-page-normalizer server/normalizers/built/pages/pages-pathname-normalizer server/normalizers/built/app/app-page-normalizer
  server/request/fallback-params shared/lib/match-remote-pattern server/dynamic-rendering-utils server/server-utils server/lib/native-proxy-matcher compiled/commander
  server/app-render/manifests-singleton server/lib/dev-bundler-service server/web/spec-extension/adapters/headers shared/lib/router/utils/format-url server/send-payload
  compiled/find-up compiled/semver server/lib/trace/request-insights server/app-render/dynamic-rendering lib/metadata/get-metadata-route lib/metadata/is-metadata-route
  server/lib/router-utils/build-data-route server/ci-info server/lib/router-utils/block-cross-site-dev server/lib/router-utils/instrumentation-node-extensions
  client/lib/console server/render-result server/lib/chrome-devtools-workspace shared/lib/router/routes/app lib/find-root server/use-cache/tiered-cache-handler
  server/pipe-readable server/app-render/staged-rendering server/lib/router-utils/proxy-request shared/lib/router/utils/resolve-param-value server/lib/mock-request
  server/lib/generate-agent-files`.split(/\s+/);

function wakil(es, muat) {
  let isi, siap = false;
  const ambil = () => { if (!siap) { isi = muat(); siap = true; } return isi; };
  return new Proxy(function () { 'use strict'; }, {
    get: (_, k) => (k === '__esModule' && !siap ? es : ambil()[k]),
    set: (_, k, v) => { ambil()[k] = v; return true; },
    has: (_, k) => k in ambil(),
    ownKeys: () => [...new Set([...Reflect.ownKeys(ambil()), 'prototype'])],
    getOwnPropertyDescriptor: (T, k) => { const d = Reflect.getOwnPropertyDescriptor(ambil(), k); if (d) d.configurable = true; return d || Reflect.getOwnPropertyDescriptor(T, k); },
    getPrototypeOf: () => Reflect.getPrototypeOf(ambil()),
    apply: (_, s, a) => Reflect.apply(ambil(), s, a),
    construct: (_, a) => Reflect.construct(ambil(), a),
  });
}
function tunda(next, versi) {
  if (!/^16\./.test(versi)) return;
  const daftar = new Set(TUNDA), diwakili = new Map(), asli = Modul._load;
  Modul._load = function (x, induk, ...sisa) {
    const d = induk?.filename;
    if (!d?.startsWith(next)) return asli.call(this, x, induk, ...sisa);
    const k = (x[0] === '.' ? path.join(path.dirname(d.slice(next.length)), x) : x.startsWith('next/dist/') ? x.slice(10) : '').replaceAll(S, '/').replace(/\.js$/, '');
    if (!daftar.has(k)) return asli.call(this, x, induk, ...sisa);
    if (!diwakili.has(k)) diwakili.set(k, wakil(!k.startsWith('compiled/') || undefined, () => asli.call(Modul, x, induk, false)));
    return diwakili.get(k);
  };
}

// Satu saja huruf di luar Latin-1 membuat V8 menyimpan seluruh sumbernya dua byte per huruf. Ditulis sebagai \uXXXX supaya cukup satu byte.
const latin = (s) => (/[^\x00-\x7f]/.test(s) ? Buffer.from(s.replace(/(\\*)([^\x00-\xff])/g, (_, g, c) => (g.length % 2 ? g.slice(1) : g) + '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0')), 'latin1').latin1Slice() : s);
// Artinya tetap sama, kecuali di dalam teks bertanda (String.raw`…`). Berkas yang mungkin memuatnya dibiarkan utuh dan tidak ikut dicatat.
const BERTANDA = /(?:(?<![\w$])(?!(?:return|case|default|else|typeof|void|in|of|throw|await|yield)\s*`)[\w$]+|[)\]])\s*`[^`]*[^\x00-\xff]/;

/**
 * Modul yang pernah dipakai dikumpulkan per build dalam satu berkas: letak hasil pencariannya, kode jadi untuk fungsi yang pernah dijalankan, dan sumbernya.
 * `akar`: modul server.js, `dist` dan `next`: folder berakhiran pemisah, `kode`: folder berkasnya, `tambal`: tambalan untuk sumber modul.
 */
module.exports = function pasang({ akar, dist, next, kode, tambal }) {
  let versi = '';
  try { versi = String(JSON.parse(fs.readFileSync(path.join(next, '../package.json'), 'utf8')).version); } catch { /* tidak terbaca: semuanya dimuat seperti biasa */ }
  tunda(next, versi);
  versi += ' ' + tambal.versi;
  const PAKET = path.join(kode, 'paket'), cari = Modul._resolveFilename, susun = Modul.prototype._compile, bacaJs = Modul._extensions['.js'];
  const milik = (f) => f.startsWith(dist) || f.includes(S + 'node_modules' + S), cap = (f) => { const s = fs.statSync(f, { throwIfNoEntry: false }); return s && s.mtimeMs + '/' + s.size; };
  /** nama berkas -> [letak, panjang kode jadi, panjang sumber, cap berkas asli, sidik, tambalan yang terpasang] */
  let paket = new Map(), letak = {}, fd = 0, baru = 0;
  /** Yang dimuat sejak menyala: nama berkas -> [naskah, sumber, cap berkas asli, tambalan yang terpasang] */
  const naskah = new Map();
  const ambil = (a, n) => { const b = Buffer.allocUnsafeSlow(n); fs.readSync(fd ||= fs.openSync(PAKET), b, 0, n, a); return b; };
  function buka() {
    try {
      const n = fs.statSync(PAKET).size - 8, j = +ambil(n, 8).latin1Slice(), p = JSON.parse(ambil(n - j, j).utf8Slice());
      if (p.versi === versi) [paket, letak] = [new Map(p.modul), p.letak];
    } catch { /* belum ada, dicatat dari nyala ini */ }
  }
  /** Kode jadi dan sumber satu modul, asalkan berkas aslinya belum berubah dan paketnya tidak rusak. */
  function keluarkan(f) {
    const p = paket.get(f);
    if (!p) return;
    const [a, k, s, c, sidik] = p, b = cap(f) === c && ambil(a, k + s);
    if (b && crc32(b) === sidik) return [b.subarray(0, k), b.subarray(k)];
    paket.delete(f);
  }
  const naskahkan = (f, sumber, cachedData) => new vm.Script(sumber, { filename: f, cachedData, importModuleDynamically: vm.constants?.USE_MAIN_CONTEXT_DEFAULT_LOADER });
  function jalankan(m, f, n) {
    const minta = (x) => m.require(x);
    minta.resolve = (x, o) => Modul._resolveFilename(x, m, false, o);
    minta.resolve.paths = (x) => Modul._resolveLookupPaths(x, m);
    Object.assign(minta, { main: process.mainModule, extensions: Modul._extensions, cache: Modul._cache });
    return n.runInThisContext().call(m.exports, m.exports, minta, m, f, path.dirname(f));
  }

  Modul._resolveFilename = function (x, induk, utama, pilihan) {
    const d = induk?.filename;
    if (pilihan || !d || (induk !== akar && !milik(d)) || Modul.isBuiltin(x)) return cari.call(this, x, induk, utama, pilihan);
    if (Modul._cache[x] || paket.has(x)) return x;
    const asal = path.dirname(d);
    let f = letak[asal]?.[x];
    if (f) return f;
    f = cari.call(this, x, induk, utama);
    // Pembantu SWC punya dua wujud, dan yang ESM lebih lambat dimuat lewat require
    const c = f.replace(/([\\/]@swc[\\/]helpers[\\/])esm([\\/][^\\/]+)\.js$/, '$1cjs$2.cjs');
    if (c !== f && fs.existsSync(c)) f = c;
    if (milik(f)) (letak[asal] ??= {})[x] = f;
    return f;
  };
  Modul._extensions['.js'] = function (m, f) {
    const p = paket.get(f), isi = keluarkan(f);
    if (!isi) return bacaJs.apply(this, arguments);
    const s = isi[1].latin1Slice(), n = naskahkan(f, s, isi[0]);
    // ditolak V8 kalau versi Node atau opsinya berubah
    if (n.cachedDataRejected) { paket.delete(f); baru += s.length; v8.setFlagsFromString('--no-flush-bytecode'); }
    tambal.sudah(p[5]);
    naskah.set(f, [n, s, p[3], p[5]]);
    return jalankan(m, f, n);
  };
  Modul.prototype._compile = function (asli, f, bentuk) {
    if (bentuk === 'module' || !milik(f)) return susun.apply(this, arguments);
    const [isi, terpasang] = tambal.pasang(asli, f), utuh = !f.startsWith(next) && BERTANDA.test(isi);
    const s = `(function (exports, require, module, __filename, __dirname) { ${utuh ? isi : latin(isi)}\n})`;
    let n;
    try { n = naskahkan(f, s); } catch { return susun.call(this, isi, f, bentuk); }
    if (!utuh) { baru += s.length; naskah.set(f, [n, s, cap(f), terpasang]); }
    return jalankan(this, f, n);
  };

  // import() di dalam modul yang dijalankan lewat vm.Script selalu mengeluarkan satu peringatan percobaan
  const ingatkan = process.emitWarning;
  process.emitWarning = function (w) { if (!String(w).startsWith('vm.USE_MAIN_CONTEXT_DEFAULT_LOADER')) ingatkan.apply(this, arguments); };

  buka();
  // Selama belum ada paketnya, kode jadi tidak dibuang supaya semuanya sempat dicatat.
  if (!paket.size) v8.setFlagsFromString('--no-flush-bytecode');
  /** Ditulis setelah halaman-halaman utama sempat dijalankan dan saat Node ditidurkan, hanya kalau banyak yang belum ada di paket. */
  return function catat() {
    v8.setFlagsFromString('--flush-bytecode'); // sebelum menulis: kode jadi hanya diterima kalau opsi V8-nya sama
    if (baru > 100000) try {
      fs.mkdirSync(kode, { recursive: true });
      for (const n of fs.readdirSync(kode)) if (n !== 'paket') fs.rmSync(path.join(kode, n), { recursive: true, force: true });
      const modul = [], sementara = PAKET + '.baru', h = fs.openSync(sementara, 'w');
      let besar = 0;
      const tulis = (b) => { fs.writeSync(h, b); besar += b.length; };
      // Urutan muatnya dipertahankan. Kode jadi yang lama dipakai lagi kalau lebih lengkap, dan modul yang kali ini tidak terpakai ikut dibawa.
      for (const f of new Set([...paket.keys(), ...naskah.keys()])) {
        const p = paket.get(f), x = naskah.get(f), k = x?.[0].createCachedData(), isi = ((!k || p?.[1] >= k.length) && keluarkan(f)) || (k && [k, Buffer.from(x[1], 'latin1')]);
        if (!isi) continue;
        modul.push([f, [besar, isi[0].length, isi[1].length, x ? x[2] : p[3], crc32(isi[1], crc32(isi[0])), x ? x[3] : p[5]]]);
        tulis(isi[0]);
        tulis(isi[1]);
      }
      const j = Buffer.from(JSON.stringify({ versi, letak, modul }));
      tulis(j);
      tulis(Buffer.from(String(j.length).padStart(8)));
      fs.closeSync(h);
      if (fd) fs.closeSync(fd);
      fd = 0;
      fs.renameSync(sementara, PAKET);
      buka();
      baru = 0;
    } catch (e) { console.log('kode jadi tidak tersimpan:', e.message); }
    naskah.clear();
  };
};
