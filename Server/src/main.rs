mod application;
mod common;
mod config;
#[path = "gateway/gateway.rs"]
mod gateway;
mod network;
mod repository;
mod service;
mod session;

use std::io;

use clap::Parser;

#[tokio::main]
async fn main() -> io::Result<()> {
    application::run(config::Config::parse()).await
}
