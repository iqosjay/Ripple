use std::{env, fs, path::Path};

fn main() {
    let schema = Path::new("internal/profile_edit_v1.rl");
    println!("cargo:rerun-if-changed={}", schema.display());
    let program = rl_compiler::Program::load(schema).unwrap_or_else(|error| panic!("{error}"));
    let output = env::var_os("OUT_DIR").expect("Cargo output directory");
    fs::write(
        Path::new(&output).join("profile_edit_v1.rs"),
        program.rust(),
    )
    .expect("write stable profile edit bindings");
}
