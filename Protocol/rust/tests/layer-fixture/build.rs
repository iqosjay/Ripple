use rl_compiler::Program;
use std::{env, fs, path::PathBuf};

fn main() {
    // The release crate never imports this schema or advertises its extra layers.
    println!("cargo:rerun-if-changed=fields.rl");
    println!("cargo:rerun-if-changed=expanded.rl");
    let compact = Program::compile(&[("fields.rl", include_str!("fields.rl"))]).unwrap();
    let full = Program::compile(&[("expanded.rl", include_str!("expanded.rl"))]).unwrap();
    assert_eq!(compact.ids(), full.ids());
    assert_eq!(compact.schema(), full.schema());
    let generated = compact.rust();
    assert_eq!(generated, full.rust());
    let directory = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    fs::write(directory.join("layers.rs"), generated).expect("write test bindings");
}
