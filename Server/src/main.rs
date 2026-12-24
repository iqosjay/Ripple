mod application;
mod common;
mod config;
mod demo;
#[path = "gateway/gateway.rs"]
mod gateway;
mod network;
mod push;
mod repository;
mod service;
mod session;
mod storage;

use std::io;

use clap::Parser;

#[tokio::main]
async fn main() -> io::Result<()> {
    application::run(config::Config::parse()).await
}
