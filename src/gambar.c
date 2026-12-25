/* Perantara tipis ke libjpeg untuk gambar.rs.
 *
 * Galat libjpeg keluar lewat longjmp, dan lompatan itu tidak boleh melewati bingkai Rust. Jadi setiap
 * panggilan yang bisa gagal dibungkus setjmp di sini, lalu Rust hanya menerima angka: 1 jadi, 0 gagal.
 * Peringatan (berkas terpotong, data rusak) dianggap gagal juga, sama dengan sharp yang dipakai Next.
 */
#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define JPEG_INTERNALS
#include "jpeglib.h"

struct galat {
  struct jpeg_error_mgr umum;
  jmp_buf pulang;
};

static void gagal(j_common_ptr c) { longjmp(((struct galat *)c->err)->pulang, 1); }
static void diam(j_common_ptr c) { (void)c; }
static void susun(j_common_ptr c, char *pesan) { (void)c; pesan[0] = 0; }
static void ulang(j_common_ptr c) { c->err->num_warnings = 0; }

static void pesan(j_common_ptr c, int tingkat)
{
  if (tingkat < 0) gagal(c);
}

static struct jpeg_error_mgr *pasang(struct galat *g)
{
  g->umum.error_exit = gagal;
  g->umum.emit_message = pesan;
  g->umum.output_message = diam;
  g->umum.format_message = susun;
  g->umum.reset_error_mgr = ulang;
  return &g->umum;
}

/* ---------- membaca ---------- */

/* Menjawab bukan nol kalau waktunya sudah habis. */
typedef int (*azn_habis)(const void *batas);

struct baca {
  struct jpeg_decompress_struct d;
  struct galat g;
  struct jpeg_progress_mgr maju;
  azn_habis habis;
  const void *batas;
};

struct azn_kepala {
  int lebar, tinggi, komponen, ruang, bertahap;
  int h[4], v[4];
};

void *azn_jpeg_buka(const unsigned char *isi, size_t panjang, struct azn_kepala *k)
{
  struct baca *b = calloc(1, sizeof(*b));
  int i;

  if (!b) return NULL;
  b->d.err = pasang(&b->g);
  if (setjmp(b->g.pulang)) {
    jpeg_destroy_decompress(&b->d);
    free(b);
    return NULL;
  }
  jpeg_create_decompress(&b->d);
  jpeg_mem_src(&b->d, isi, (unsigned long)panjang);
  jpeg_read_header(&b->d, TRUE);
  k->lebar = (int)b->d.image_width;
  k->tinggi = (int)b->d.image_height;
  k->komponen = b->d.num_components;
  k->ruang = b->d.jpeg_color_space;
  k->bertahap = b->d.progressive_mode;
  for (i = 0; i < 4 && i < b->d.num_components; i++) {
    k->h[i] = b->d.comp_info[i].h_samp_factor;
    k->v[i] = b->d.comp_info[i].v_samp_factor;
  }
  return b;
}

/* Dipanggil libjpeg di setiap baris iMCU, juga selama JPEG bertahap dikumpulkan. */
static void maju(j_common_ptr c)
{
  struct baca *b = (struct baca *)c;
  if (b->habis(b->batas)) gagal(c);
}

/* Memulai dekode ke bidang YCbCr mentah. dct[i] adalah sisi blok hasil komponen i: 8 utuh, 4 separuh,
 * 2 seperempat, 1 seperdelapan. libjpeg sendiri memperbesar warna 4:2:0 lewat IDCT kalau terang dikecilkan,
 * padahal warnanya akan dikecilkan lagi; karena itu ukurannya dipasang ulang setelah dekode disiapkan,
 * dengan cara yang sama seperti TurboJPEG. */
int azn_jpeg_mulai(void *p, const int *dct, azn_habis habis, const void *batas)
{
  struct baca *b = p;
  int i;

  if (setjmp(b->g.pulang)) return 0;
  b->habis = habis;
  b->batas = batas;
  b->maju.progress_monitor = maju;
  b->d.progress = &b->maju;
  b->d.raw_data_out = TRUE;
  b->d.out_color_space = b->d.jpeg_color_space;
  b->d.dct_method = JDCT_ISLOW;
  b->d.scale_num = (unsigned int)dct[0];
  b->d.scale_denom = DCTSIZE;
  if (!jpeg_start_decompress(&b->d)) return 0;
  for (i = 0; i < b->d.num_components; i++) {
    jpeg_component_info *k = &b->d.comp_info[i];
    k->DCT_scaled_size = dct[i];
    k->MCU_sample_width = k->MCU_width * dct[i];
  }
  (*b->d.idct->start_pass)(&b->d);
  return 1;
}

/* Satu baris iMCU. baris[i] menunjuk v_samp * dct[i] penunjuk baris. */
int azn_jpeg_baris(void *p, unsigned char ***baris)
{
  struct baca *b = p;

  if (setjmp(b->g.pulang)) return 0;
  return jpeg_read_raw_data(&b->d, baris, (JDIMENSION)(b->d.max_v_samp_factor * DCTSIZE)) != 0;
}

/* Ekor berkasnya sengaja tidak dibaca sampai habis: libvips juga tidak, karena semua titiknya sudah didapat. */
void azn_jpeg_tutup(void *p)
{
  struct baca *b = p;

  if (!b) return;
  jpeg_destroy_decompress(&b->d);
  free(b);
}

/* ---------- menulis ---------- */

typedef int (*azn_tampung)(const unsigned char *isi, size_t panjang, void *ke);

struct tulis {
  struct jpeg_compress_struct c;
  struct galat g;
  struct jpeg_destination_mgr tujuan;
  azn_tampung tampung;
  void *ke;
  JOCTET kotak[8192];
};

static void tujuan_mulai(j_compress_ptr c)
{
  struct tulis *t = (struct tulis *)c;
  t->tujuan.next_output_byte = t->kotak;
  t->tujuan.free_in_buffer = sizeof(t->kotak);
}

static boolean tujuan_penuh(j_compress_ptr c)
{
  struct tulis *t = (struct tulis *)c;
  if (!t->tampung(t->kotak, sizeof(t->kotak), t->ke)) gagal((j_common_ptr)c);
  tujuan_mulai(c);
  return TRUE;
}

static void tujuan_selesai(j_compress_ptr c)
{
  struct tulis *t = (struct tulis *)c;
  size_t isi = sizeof(t->kotak) - t->tujuan.free_in_buffer;
  if (isi && !t->tampung(t->kotak, isi, t->ke)) gagal((j_common_ptr)c);
}

struct azn_bidang {
  const unsigned char *isi;
  int langkah;
};

/* Menulis JPEG dari bidang 4:2:0 (atau terang saja kalau komponen 1). Tiap bidang harus sudah diganjal
 * sampai kelipatan satu MCU. tabel: 0 tabel baku JPEG, 2 disetel untuk MS-SSIM, 3 yang dipakai sharp.
 * hemat: dua lintasan dengan tabel Huffman sendiri. */
int azn_jpeg_tulis(const struct azn_bidang *bidang, int komponen, int lebar, int tinggi, int mutu,
                   int tabel, int hemat, const unsigned char *icc, size_t icc_panjang,
                   azn_tampung tampung, void *ke)
{
  struct tulis *t = calloc(1, sizeof(*t));
  JSAMPROW y[2 * DCTSIZE], cb[DCTSIZE], cr[DCTSIZE];
  JSAMPARRAY baris[3];
  int i, atas, mcu;

  if (!t) return 0;
  t->c.err = pasang(&t->g);
  t->tampung = tampung;
  t->ke = ke;
  if (setjmp(t->g.pulang)) {
    jpeg_destroy_compress(&t->c);
    free(t);
    return 0;
  }
  jpeg_create_compress(&t->c);
  t->tujuan.init_destination = tujuan_mulai;
  t->tujuan.empty_output_buffer = tujuan_penuh;
  t->tujuan.term_destination = tujuan_selesai;
  t->c.dest = &t->tujuan;
  t->c.image_width = (JDIMENSION)lebar;
  t->c.image_height = (JDIMENSION)tinggi;
  t->c.input_components = komponen;
  t->c.in_color_space = komponen == 1 ? JCS_GRAYSCALE : JCS_YCbCr;
  jpeg_c_set_int_param(&t->c, JINT_COMPRESS_PROFILE, JCP_FASTEST);
  jpeg_set_defaults(&t->c);
  jpeg_c_set_int_param(&t->c, JINT_BASE_QUANT_TBL_IDX, tabel);
  jpeg_set_quality(&t->c, mutu, TRUE);
  t->c.raw_data_in = TRUE;
  t->c.dct_method = JDCT_ISLOW;
  t->c.optimize_coding = hemat ? TRUE : FALSE;
  jpeg_start_compress(&t->c, TRUE);
  if (icc_panjang) {
    /* paling banyak 65533 byte per penanda, 14 di antaranya kepala */
    size_t dari = 0, muat = 65519;
    int ke_ = 1, jumlah = (int)((icc_panjang + muat - 1) / muat);
    for (; dari < icc_panjang; dari += muat, ke_++) {
      size_t n = icc_panjang - dari < muat ? icc_panjang - dari : muat, j;
      jpeg_write_m_header(&t->c, JPEG_APP0 + 2, (unsigned int)(n + 14));
      for (j = 0; j < 12; j++) jpeg_write_m_byte(&t->c, "ICC_PROFILE"[j]);
      jpeg_write_m_byte(&t->c, ke_);
      jpeg_write_m_byte(&t->c, jumlah);
      for (j = 0; j < n; j++) jpeg_write_m_byte(&t->c, icc[dari + j]);
    }
  }
  baris[0] = y;
  baris[1] = cb;
  baris[2] = cr;
  mcu = t->c.max_v_samp_factor * DCTSIZE;
  for (atas = 0; atas < tinggi; atas += mcu) {
    for (i = 0; i < mcu; i++) y[i] = (JSAMPROW)bidang[0].isi + (size_t)(atas + i) * bidang[0].langkah;
    for (i = 0; komponen == 3 && i < DCTSIZE; i++) {
      cb[i] = (JSAMPROW)bidang[1].isi + (size_t)(atas / 2 + i) * bidang[1].langkah;
      cr[i] = (JSAMPROW)bidang[2].isi + (size_t)(atas / 2 + i) * bidang[2].langkah;
    }
    jpeg_write_raw_data(&t->c, baris, (JDIMENSION)mcu);
  }
  jpeg_finish_compress(&t->c);
  jpeg_destroy_compress(&t->c);
  free(t);
  return 1;
}
