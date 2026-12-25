// Dibuat oleh azzuranext setiap kali mulai. Tambalan kecil pada Next.js yang dipasang saat modulnya dimuat, tanpa menyentuh berkasnya.
// Setiap kelompok hanya dipasang kalau semua polanya cocok tepat satu kali. Kalau tidak, modul itu berjalan seperti aslinya.
// AZN_TANPA=segmen,html,... mematikan kelompok tertentu.
'use strict';
const { createHash } = require('node:crypto');
const { isUtf8 } = require('node:buffer');
const { crc32 } = require('node:zlib');
const { readFileSync } = require('node:fs');
const lewati = new Set((process.env.AZN_TANPA || '').split(','));
const siap = {};
const sha256 = (s) => createHash('sha256').update(s).digest('hex');
/** Modul server.js, tempat Next.js diminta. */
let pangkal;
/** Ingatan kecil untuk fungsi satu argumen. Yang terlama dibuang kalau penuh. */
const hafal = (f, batas) => { const m = new Map(); return (k) => { let x = m.get(k); if (x === undefined) { if (m.size >= batas) m.delete(m.keys().next().value); m.set(k, x = f(k, m)); } return x; }; };

// ---- potongan per segmen ----
// Next menguraikan ulang data halaman lalu menyusun tiap segmennya untuk pratinjau tautan, padahal hampir tidak ada yang memintanya.
// Di sini yang disimpan hanya bahannya. Segmennya baru disusun ketika ada yang meminta.
let templat = 0, asing = 0;
class Segmen {
  constructor(susun) { this.susun = susun; }
  siapkan() { return this.janji ??= this.susun().then((m) => { this.isi = m; this.susun = null; return m; }); }
  async get(k) { return (this.isi ?? await this.siapkan()).get(k); }
}
const jeda = () => new Promise((r) => setImmediate(r));
async function tunda(M, a) {
  if (!templat || asing) return M.collectSegmentData(...a);
  if (!siap.html) for (let i = 0; i < 4; i++) await jeda(); // aslinya juga memberi waktu sebanyak ini sebelum galat diperiksa
  // Daftar komponen klien dicari Next menurut rute yang sedang dikerjakan. Cukup itu yang dibawa, bukan seluruh keadaan permintaannya.
  const { workAsyncStorage: kerja } = pangkal.require('next/dist/server/app-render/work-async-storage.external'), { route, page, durableUseCacheEntries } = kerja.getStore();
  return new Segmen(() => kerja.run({ route, page, durableUseCacheEntries }, () => M.collectSegmentData(...a)));
}

// ---- penampung HTML ----
// Pengganti rantai enam aliran milik Next: potongan React langsung ditulis ke satu penampung, lalu disisipi sekali jalan.
let kasar = Buffer.allocUnsafeSlow(524288), pemilik = null;
const cukup = (n) => { if (kasar.length < n) { const b = Buffer.allocUnsafeSlow(Math.max(n, kasar.length * 2)); kasar.copy(b); kasar = b; } };
/** Penampungnya dipakai bergantian. Pemilik yang belum selesai menyimpan dulu tulisannya. */
function pinjam(w) { if (pemilik) pemilik.sisa = Buffer.from(kasar.subarray(0, pemilik.n)); pemilik = w; if (w?.sisa) { cukup(w.n); w.sisa.copy(kasar); w.sisa = null; } }
class Wadah {
  constructor() { this.azn = true; this.n = 0; this.sisa = null; this.selesai = new Promise((ya, tidak) => { this.ya = ya; this.tidak = tidak; }); this.selesai.catch(() => {}); }
  // Halaman terdiri dari belasan ribu potongan yang rata-rata belasan huruf. Untuk yang sependek itu, menyalin sendiri lebih murah daripada memanggil fungsi bawaan.
  tulis(x) {
    if (pemilik !== this) pinjam(this);
    const teks = typeof x === 'string', p = x.length;
    let n = this.n;
    cukup(n + p * 3);
    const k = kasar;
    if (p <= 64) {
      let i = 0;
      if (teks) for (let c; i < p && (c = x.charCodeAt(i)) < 128; i++) k[n + i] = c; else for (; i < p; i++) k[n + i] = x[i];
      if (i === p) { this.n = n + p; return; }
    }
    if (teks) n += k.write(x, n); else { k.set(x, n); n += p; }
    this.n = n;
  }
  write(x) { this.tulis(x); return true; }
  end() { if (pemilik !== this) pinjam(this); pemilik = null; this.isi = Buffer.from(kasar.subarray(0, this.n)); this.ya(); }
  destroy(e) { if (pemilik === this) pemilik = null; this.tidak(e || new Error('penyusunan HTML dihentikan')); }
  on() { return this; }
  // dipakai kalau halamannya tidak biasa: isinya dikembalikan sebagai aliran, lalu diolah kode asli Next
  alir() { const p = new (require('node:stream').PassThrough)(); this.selesai.then(() => p.end(this.isi), (e) => p.destroy(e)); return p; }
}
const IKON = Buffer.from('<meta name="«nxt-icon»"'), KEPALA = Buffer.from('</head>'), EKOR = Buffer.from('</body></html>');
const AWAL = '<script>self.__next_f.push([1,', AKHIR = '])</script>', MULA = '<script>(self.__next_f=self.__next_f||[]).push([0])</script>';
// Data halaman ditulis di dalam <script> sebagai teks JSON, dengan & < > U+2028 U+2029 diganti urutan \u.
// Byte UTF-8 dibaca sebagai latin1 dan ditulis lagi sebagai latin1, jadi tidak perlu diuraikan menjadi huruf dulu.
const LOLOS = { '&': '\\u0026', '>': '\\u003e', '<': '\\u003c', '\xe2\x80\xa8': '\\u2028', '\xe2\x80\xa9': '\\u2029' };
const lolos = (b) => JSON.stringify(Buffer.from(b.buffer, b.byteOffset, b.byteLength).toString('latin1')).replace(/[&><]|\xe2\x80[\xa8\xa9]/g, (c) => LOLOS[c]);
/** Hasilnya sama dengan continueFizzStream untuk halaman yang seluruhnya sudah jadi. null berarti pakai cara asli. */
async function susun(w, hasil, nonce, sisip, ikon, rilis) {
  if (!hasil || nonce || rilis) return null;
  await w.selesai;
  const h = w.isi, potong = hasil.asChunks(), i = h.indexOf(IKON), k = h.indexOf(KEPALA);
  // Aliran asli melihat 64 KB pertama sebagai satu potong. Kepala halaman yang lebih panjang dari itu diserahkan kepadanya.
  if (k < 0 || k > 57344 || !potong.every((b) => isUtf8(b))) return null;
  let lebih = '', a = 0;
  if (i >= 0) { lebih = i < k ? '' : await ikon(); a = i + IKON.length; a += h[a] === 47 ? 2 : 1; }
  // Aslinya meminta sisipan sebelum setiap potong, dan yang kedua dan seterusnya biasanya kosong. Kalau tidak, letaknya bergantung pada potongannya, jadi diserahkan ke aslinya.
  const satu = await sisip(), dua = await sisip(), e = h.indexOf(EKOR);
  if (dua) { const sudah = [satu, dua]; w.sisip = async () => (sudah.length ? sudah.shift() : sisip()); return null; }
  if (pemilik) pinjam(null);
  let n = 0;
  const salin = (x, y) => { cukup(n + y - x); n += h.copy(kasar, n, x, y); }, teks = (s) => { cukup(n + s.length * 3); n += kasar.write(s, n); };
  const isi = (x, y) => { if (i >= x && i < y) { salin(x, i); teks(lebih); salin(a, y); } else salin(x, y); };
  isi(0, k); teks(satu); isi(k, e < 0 ? h.length : e); if (e >= 0) isi(e + EKOR.length, h.length);
  teks(MULA);
  for (const b of potong) {
    const t = AWAL + lolos(b) + AKHIR;
    cukup(n + t.length);
    n += kasar.write(t, n, 'latin1');
  }
  teks('</body></html>');
  return Buffer.from(kasar.subarray(0, n));
}
/** Sisipan yang isinya hanya skrip polyfill selalu sama, cukup disusun React satu kali. */
const sekali = hafal(() => ({}), 8);

// ---- jawaban fetch dari simpanan ----
// Next membuka base64, membuat Response, lalu undici membacanya kembali sebagai aliran. Di sini teksnya langsung diserahkan.
// Selain json() dan text(), semuanya ditangani Response sungguhan yang baru dibuat kalau diminta.
const R = Response.prototype;
class Jawab {
  #d; #tajuk; #asli; #habis = false;
  constructor(d) { this.#d = d; }
  get status() { return this.#d.status; }
  get ok() { return this.#d.status >= 200 && this.#d.status <= 299; }
  get statusText() { return ''; }
  get headers() { return this.#asli ? this.#asli.headers : (this.#tajuk ??= new Headers(this.#d.headers)); }
  get bodyUsed() { return this.#asli ? this.#asli.bodyUsed : this.#habis; }
  // Dua giliran tunggu ini sama banyaknya dengan aslinya, supaya urutan komponen yang selesai, dan karena itu urutan baris data halaman, tidak bergeser.
  async json() { if (this.#asli || this.#habis) return this.lengkap().json(); const s = this.#ambil(); await null; await null; return JSON.parse(s); }
  async text() { if (this.#asli || this.#habis) return this.lengkap().text(); const s = this.#ambil(); await null; await null; return s; }
  #ambil() { this.#habis = true; const { isi, ascii } = this.#d.azn; return isi.toString(ascii ? 'latin1' : 'utf8'); }
  lengkap() { if (!this.#asli) { this.#asli = new Response(this.#d.azn.isi, { headers: this.headers, status: this.#d.status }); Object.defineProperty(this.#asli, 'url', { value: this.#d.url }); if (this.#habis) this.#asli.text(); } return this.#asli; }
}
for (const n of Reflect.ownKeys(R)) {
  const p = Object.getOwnPropertyDescriptor(R, n);
  if (Object.hasOwn(Jawab.prototype, n) || !(p.get || typeof p.value === 'function')) continue;
  Object.defineProperty(Jawab.prototype, n, p.get ? { get() { return this.lengkap()[n]; }, configurable: true, enumerable: p.enumerable } : { value(...a) { return this.lengkap()[n](...a); }, configurable: true, writable: true, enumerable: p.enumerable });
}
Object.setPrototypeOf(Jawab.prototype, R);
Jawab.prototype.constructor = Response;
const jawab = (d) => (d.azn ? new Jawab(d) : new Response(Buffer.from(d.body, 'base64'), { headers: d.headers, status: d.status }));

// Mengingat hasil import() yang berhasil. Next memuat ulang cacheHandler pada setiap permintaan.
const muat = (f) => `__azn.hafal((k,m)=>{const p=(${f})(k);p.catch(()=>m.delete(k));return p},8)`;
const STATIS = ['get isDynamic(){return"string"!=typeof this.response&&!Buffer.isBuffer(this.response)}toUnchunkedString($1=!1){if(null===this.response)return"";if(Buffer.isBuffer(this.response))return this.response;'];
const TAMBAL = [
  { nama: 'segmen', berkas: /app-page(?:-turbo)?\.runtime\.prod\.js$/, ganti: [
    [/\.segmentData=await (\w+)\.collectSegmentData\(((?:[^()]|\([^()]*\))*)\)/, '.segmentData=await __azn.tunda($1,[$2])'],
  ] },
  { nama: 'html', berkas: /app-page(?:-turbo)?\.runtime\.prod\.js$/, ganti: [
    [/\{waitForAllReady:!0\}\),(\w+)=await \w+\((\w+)\.asStream\(\)\);(\w+\.flightData=\1,await [^;]*;let (\w+)=[^;]*;return\{error:void 0,digestErrorsMap:\w+,ssrErrors:\w+,stream:await )(\w+)\((\w+),(\{inlinedDataStream:\w+\(\w+\(\2\.consumeAsStream\(\),(\w+),null,(\w+)\),\9\?\w+:void 0,\8\),waitForAllReady:!0,getServerInsertedHTML:)\4(,getServerInsertedMetadata:(\w+),deploymentId:([\w.]+)\})\)/,
      '{waitForAllReady:!0,azn:1}),$1=Buffer.concat($2.asChunks());$3(await __azn.susun($6,$9?null:$2,$8,$4,$11,$12)??await $5($6.alir(),$7$6.sisip??$4$10))'],
    [/let (\w+)=await (\w+)\((\w+)\.stream\);(?=if\(void 0!==)/, 'let $1=Buffer.isBuffer($3.stream)?$3.stream:await $2($3.stream);'],
    [/(async function \w+\(\w+,\w+,(\w+)\)\{let \w+=)(?=new \w+\.PassThrough,\w+=\(0,\w+\.\w+\)\(\),\w+=\(0,\w+\.\w+\)\(\),\w+=\(null==\2\?void 0:\2\.waitForAllReady\)===!0)/, '$1$2&&$2.azn?new __azn.Wadah:'],
    [/(\.flush&&\w+\.flush\(\)\}var \w+=null,\w+=0,\w+=!0;function \w+\((\w+),(\w+)\)\{)(?=if\("string"==typeof \3\))/, '$1if($2.azn)return void $2.tulis($3);'],
    [/get isDynamic\(\)\{return"string"!=typeof this\.response\}toUnchunkedString\((\w+)=!1\)\{if\(null===this\.response\)return"";/, ...STATIS],
  ] },
  { nama: 'polyfill', berkas: /app-page(?:-turbo)?\.runtime\.prod\.js$/, ganti: [
    [/(if\(0===(\w+)\.length&&0===(\w+)\.length&&0===(\w+)\.length&&Array\.isArray\((\w+)\)&&0===\5\.length\)return"";)(let\{stream:(\w+)\}=await \w+\(\(0,\w+\.jsxs\)\(\w+\.Fragment,\{children:\[\2,\5,\3,\4\]\}\),\{progressiveChunkSize:1048576\}\);)return \2=\[\],\3=\[\],(\w+)\(\7\)/,
      '$1let azn=0===$3.length&&0===$4.length&&Array.isArray($5)&&0===$5.length?__azn.sekali(JSON.stringify($2.map(x=>x.props))):{};if(void 0!==azn.teks)return $2=[],azn.teks;$6return $2=[],$3=[],azn.teks=await $8($7)'],
  ] },
  { nama: 'segmen-templat', berkas: /[\\/]server[\\/](?:chunks|app)[\\/]/, bila: '.segmentData.get(', ganti: [
    [/let (\w+)=(\w+)\.segmentData\.get\((\w+)\);(?=return void 0!==\1\?)/, 'let $1=await $2.segmentData.get($3);'],
  ], cocok() { templat++; }, gagal() { asing++; } },
  { nama: 'kirim', berkas: /[\\/]server[\\/](?:chunks|app)[\\/]/, bila: 'get isDynamic(){', ganti: [
    [/get isDynamic\(\)\{return"string"!=typeof this\.response\}toUnchunkedString\((\w+)=!1\)\{if\(null===this\.response\)return"";/, ...STATIS],
  ] },
  { nama: 'jawab', berkas: /[\\/](?:server[\\/](?:chunks|app)[\\/].*|[^\\/]*runtime\.prod)\.js$/, bila: '.body,"base64")', ganti: [
    [/new Response\(Buffer\.from\((\w+)\.body,"base64"\),\{headers:\1\.headers,status:\1\.status\}\)/, '__azn.jawab($1)'],
  ] },
  // Next mengukur setiap data simpanan dengan JSON.stringify hanya untuk batas 2 MB, yang tidak berlaku bagi cacheHandler sendiri.
  { nama: 'ukuran', berkas: /[\\/](?:incremental-cache[\\/]index|[^\\/]*runtime\.prod|server[\\/](?:chunks|app)[\\/].*)\.js$/, bila: 'hasCustomCacheHandler', ganti: [
    [/(?<=(?:let|const) \w+ ?= ?)JSON\.stringify\(\w+\)\.length(?=;\s*if ?\(\w+\.fetchCache && ?\w+ ?> ?2|;if\(\w+\.fetchCache&&\w+>2097152&&)/, '(this.hasCustomCacheHandler ? 0 : $&)'],
  ], gagal: ringankan },
  { nama: 'sidik', berkas: /[\\/](?:incremental-cache[\\/]index|[^\\/]*runtime\.prod)\.js$/, bila: 'hasCustomCacheHandler', ganti: [
    [/return (?:crypto1|\w+\("crypto"\))\.createHash\(["']sha256["']\)\.update\((\w+)\)\.digest\(["']hex["']\)/, 'return __azn.sidik($1)'],
  ] },
  { nama: 'muat', berkas: /[\\/](?:dist[\\/]server[\\/]next-server|[^\\/]*runtime\.prod)\.js$/, bila: 'import(', ganti: [
    [/(?<= : |[,; ]\w+=)(\(id\)=>import\(id\)\.then\(\(mod\)=>mod\.default \|\| mod\)|(\w+)=>import\(\2\)\.then\((\w+)=>\3\.default\|\|\3\))/, (f) => muat(f)],
  ] },
];
/** Cadangan kalau pola "ukuran" tidak cocok: ukuran halaman jadi tidak dihitung, dari mana pun dimintanya. */
let ringan = false;
function ringankan() {
  if (ringan) return;
  ringan = true;
  const asli = JSON.stringify;
  JSON.stringify = function (v, ...sisa) { return v !== null && typeof v === 'object' && v.kind === 'APP_PAGE' && 'rscData' in v ? '' : asli(v, ...sisa); };
}
const kelompok = new Map(TAMBAL.map((t) => [t.nama, t])), dikeluhkan = new Set();
/** Mencatat tambalan yang sudah ada di sumber satu modul. Nama berawalan ! berarti polanya tidak cocok. */
function sudah(daftar = []) {
  for (const n of daftar) {
    const t = kelompok.get(n.replace('!', ''));
    if (n[0] === '!') t?.gagal?.(); else { siap[n] = true; t?.cocok?.(); }
  }
}
/** Hasilnya sumber yang sudah ditambal, dan daftar tambalannya untuk `sudah`. */
function pasang(isi, berkas) {
  const daftar = [];
  for (const t of TAMBAL) {
    if (lewati.has(t.nama) || !t.berkas.test(berkas) || (t.bila && !isi.includes(t.bila))) continue;
    let baru = isi, cocok = true;
    for (const [cari, ganti] of t.ganti) {
      const m = cari.exec(baru);
      cocok = !!m && !cari.test(baru.slice(m.index + m[0].length));
      if (!cocok) break;
      baru = baru.replace(cari, ganti);
    }
    if (cocok) isi = baru; else if (!dikeluhkan.has(t.nama)) { dikeluhkan.add(t.nama); console.log('tambalan', t.nama, 'tidak cocok dengan', berkas); }
    daftar.push(cocok ? t.nama : '!' + t.nama);
  }
  sudah(daftar);
  return [isi, daftar];
}

/** Tanpa `p`, tidak ada yang ditambal. `versi` berubah kalau tambalannya berubah, supaya kode jadi yang lama tidak dipakai. */
exports.tambal = (p) => {
  if (!p) return { versi: 'polos', pasang: (isi) => [isi, []], sudah() {} };
  pangkal = p;
  const pendek = hafal(sha256, 128); // kunci yang panjang memuat badan permintaannya, jadi tidak ditahan di RAM
  globalThis.__azn = { siap, tunda, Wadah, susun, sekali, jawab, hafal, sidik: (s) => (s.length > 2048 ? sha256 : pendek)(s) };
  return { versi: crc32(readFileSync(__filename)) + ' ' + [...lewati], pasang, sudah };
};

// ---- fungsi bawaan yang mahal ----
exports.bawaan = () => {
  if (!lewati.has('salin')) {
    // structuredClone mengubah data menjadi byte lalu menguraikannya lagi. Untuk objek dan larik biasa cukup disalin satu per satu.
    const penuh = globalThis.structuredClone, LAIN = Symbol();
    const salin = (x, m) => {
      if (typeof x !== 'object' || x === null) { if (typeof x === 'function' || typeof x === 'symbol') throw LAIN; return x; }
      const ada = m.get(x);
      if (ada) return ada;
      const larik = Array.isArray(x), k = Object.keys(x), p = Object.getPrototypeOf(x);
      if (larik ? p !== Array.prototype || k.length !== x.length : p !== Object.prototype && p !== null) throw LAIN;
      const h = larik ? new Array(k.length) : {};
      m.set(x, h);
      if (larik) for (let i = 0; i < h.length; i++) h[i] = salin(x[i], m); else for (const q of k) { if (q === '__proto__') throw LAIN; h[q] = salin(x[q], m); }
      return h;
    };
    globalThis.structuredClone = function structuredClone(x, o) { if (o === undefined && arguments.length) try { return salin(x, new Map()); } catch (e) { if (e !== LAIN && !(e instanceof RangeError)) throw e; } return penuh(...arguments); };
  }
  if (!lewati.has('tanggal')) {
    // Dengan opsi, setiap toLocale...String() membangun pembentuk tanggal ICU yang baru. Yang bahasa dan opsinya sama cukup dibuat sekali.
    const TGL = ['weekday', 'year', 'month', 'day'], JAM = ['dayPeriod', 'hour', 'minute', 'second', 'fractionalSecondDigits'];
    const bentuk = hafal((k) => new Intl.DateTimeFormat(...JSON.parse(k)), 32);
    for (const [nama, wajib] of [['toLocaleDateString', TGL], ['toLocaleTimeString', JAM], ['toLocaleString', [...TGL, ...JAM]]]) {
      const semula = Date.prototype[nama];
      const f = function (bahasa, opsi) {
        const t = this instanceof Date ? this.getTime() : NaN;
        // Tanpa salah satu isian ini, JavaScript menambahkan isian bawaan yang berbeda untuk tiap fungsi. Itu diserahkan ke aslinya.
        if (t !== t || typeof bahasa !== 'string' || typeof opsi !== 'object' || opsi === null || !wajib.some((k) => opsi[k] !== undefined) || opsi.dateStyle !== undefined || opsi.timeStyle !== undefined) return semula.apply(this, arguments);
        try { return bentuk(JSON.stringify([bahasa, opsi])).format(t); } catch { return semula.apply(this, arguments); }
      };
      Object.defineProperty(f, 'name', { value: nama });
      Object.defineProperty(f, 'length', { value: 0 });
      Object.defineProperty(Date.prototype, nama, { value: f, writable: true, configurable: true, enumerable: false });
    }
  }
};
