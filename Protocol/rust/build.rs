use std::{env, fs, path::Path};

fn main() {
    let source = Path::new("../ripple/v1");
    println!("cargo:rerun-if-changed={}", source.display());
    let schema = rl_compiler::Program::load(source).unwrap_or_else(|error| panic!("{error}"));
    let directory = env::var_os("OUT_DIR").expect("Cargo output directory");
    fs::write(Path::new(&directory).join("ripple.v1.rs"), schema.rust())
        .expect("write RL bindings");
}
