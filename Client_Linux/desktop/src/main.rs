#[cfg(target_os = "linux")]
mod desktop;

#[cfg(target_os = "linux")]
fn main() {
    desktop::run();
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Ripple for Linux requires Linux.");
    std::process::exit(1);
}
