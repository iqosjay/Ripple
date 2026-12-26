fn main() {
    println!("cargo:rerun-if-changed=third_party/ffmpeg/float_dsp.h");
    println!("cargo:rerun-if-changed=third_party/ffmpeg/float_scalarproduct.c");
    cc::Build::new()
        .file("third_party/ffmpeg/float_scalarproduct.c")
        .flag_if_supported("-fvisibility=hidden")
        .compile("ripple_ffmpeg_dsp");
}
