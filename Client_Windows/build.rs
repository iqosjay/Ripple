#[cfg(windows)]
#[path = "src/brand.rs"]
mod brand;
#[cfg(windows)]
fn main() {
    use std::{env, fs, path::PathBuf};
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    println!("cargo:rerun-if-changed=src/brand.rs");
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("ripple.ico");
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let mut icon = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut offset = 6 + 16 * sizes.len() as u32;
    let mut pixels = vec![];
    for n in sizes {
        let stride = n.div_ceil(32) * 4;
        let size = 40 + n * n * 4 + n * stride;
        icon.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        icon.extend(size.to_le_bytes());
        icon.extend(offset.to_le_bytes());
        offset += size;
        for v in [40, n, n * 2, 32 * 65536 + 1, 0, n * n * 4, 0, 0, 0, 0] {
            pixels.extend(v.to_le_bytes())
        }
        for line in brand::logo(n).chunks_exact(n as usize * 4).rev() {
            pixels.extend(line)
        }
        pixels.resize(pixels.len() + (n * stride) as usize, 0)
    }
    icon.extend(pixels);
    fs::write(&path, icon).unwrap();
    winresource::WindowsResource::new()
        .set_icon(path.to_str().unwrap())
        .set("ProductName", "Ripple")
        .set("FileDescription", "涟音 Ripple")
        .set("OriginalFilename", "RippleDesktop.exe")
        .compile()
        .expect("Windows resources");
}
#[cfg(not(windows))]
fn main() {}
