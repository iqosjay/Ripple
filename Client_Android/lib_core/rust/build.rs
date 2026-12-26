use std::{env, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=RIPPLE_NATIVE_DEPS");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-cdylib-link-arg=-Wl,-z,max-page-size=16384");
        println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,libripple.so");
    } else if !cfg!(feature = "host-sqlite") {
        return;
    }

    let deps = env::var_os("RIPPLE_NATIVE_DEPS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../.local/native-deps")
        });
    let sqlite = deps.join("sqlite-amalgamation-3550000");
    for name in ["sqlite3.c", "sqlite3.h"] {
        let path = sqlite.join(name);
        assert!(
            path.is_file(),
            "Missing {}. See Client_Android/lib_core/README.md",
            path.display()
        );
        println!("cargo:rerun-if-changed={}", path.display());
    }
    cc::Build::new()
        .file(sqlite.join("sqlite3.c"))
        .include(sqlite)
        .define("SQLITE_OMIT_LOAD_EXTENSION", None)
        .define("SQLITE_SECURE_DELETE", None)
        .define("SQLITE_TEMP_STORE", "3")
        .define("SQLITE_DQS", "0")
        .flag_if_supported("-fvisibility=hidden")
        .warnings(false)
        .compile("ripple_sqlite");
}
