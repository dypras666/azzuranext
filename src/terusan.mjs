// Dibuat oleh azzuranext setiap kali mulai, untuk aplikasi yang simpanannya tidak diganti: cacheHandler buatan sendiri, atau cacheComponents.
// Simpanannya bekerja seperti aslinya. Hanya kabar revalidate-nya yang diteruskan ke pelayan di depan, supaya perubahan langsung terlihat.
import { createRequire } from 'node:module';
const asal = globalThis.__aznSimpanan, modul = asal ? await import(asal) : createRequire(process.env.AZN_AKAR + '/server.js')('next/dist/server/lib/incremental-cache/file-system-cache');
const luar = modul.default || modul, Dasar = luar.default || luar, sudah = new WeakSet();

export default class extends Dasar {
  constructor(...a) {
    super(...a);
    // Next membuatnya lagi pada setiap permintaan, dan simpanan buatan sendiri sering menjawab dengan benda yang itu-itu juga.
    if (sudah.has(this)) return;
    sudah.add(this);
    const asli = this.revalidateTag;
    this.revalidateTag = async (...b) => {
      const h = await asli?.apply(this, b);
      if (process.platform !== 'win32') process.kill(process.ppid, 'SIGUSR2');
      return h;
    };
  }
}
