use std::{io, path::Path};

fn main() -> io::Result<()> {
    let root = Path::new("..");
    let contracts = root.join("ripple/v1");
    println!("cargo:rerun-if-changed={}", contracts.display());
    println!("cargo:rerun-if-env-changed=PROTOC");
    // The frame imports the entire v1 package. Generated bindings stay in OUT_DIR.
    prost_build::Config::new()
        // Keep every event and frame from reserving inline space for a complete message.
        .boxed(".ripple.v1.SyncEvent.update.message")
        .boxed(".ripple.v1.SyncEvent.update.conversation")
        .compile_protos(&[contracts.join("frame.proto")], &[root])
}
