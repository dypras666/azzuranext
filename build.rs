//! Membangun perantara C ke libjpeg (src/gambar.c). Tajuk libjpeg dipinjam dari crate mozjpeg-sys.

fn main() {
    println!("cargo:rerun-if-changed=src/gambar.c");
    let tajuk = std::env::var_os("DEP_JPEG_INCLUDE").expect("mozjpeg-sys belum dibangun");
    let mut c = cc::Build::new();
    for j in std::env::split_paths(&tajuk) {
        c.include(j);
    }
    c.file("src/gambar.c").compile("azngambar");
}
