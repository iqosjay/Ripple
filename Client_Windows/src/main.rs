#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
mod app;
#[cfg(windows)]
mod brand;
#[cfg(windows)]
mod calls_media;
#[cfg(windows)]
mod canvas;
#[cfg(windows)]
mod emoji;
#[cfg(windows)]
mod media;
#[cfg(windows)]
mod model;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod player;
#[cfg(windows)]
mod storage;
#[cfg(windows)]
mod web_surface;
#[cfg(windows)]
mod window;
#[cfg(windows)]
mod worker;
#[cfg(windows)]
fn main() {
    window::run()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Ripple Desktop requires Windows.");
}
