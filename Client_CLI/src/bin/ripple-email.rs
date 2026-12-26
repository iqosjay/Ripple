//! Double-click entry point. The public service address and trusted CA ship together.
use std::{
    io::{self, IsTerminal},
    process::ExitCode,
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    if let Err(error) = ripple_cli::run_email().await {
        eprintln!("Ripple 无法连接或会话已结束 · {error}");
        if io::stdin().is_terminal() {
            eprintln!("按 Enter 关闭");
            let _ = io::stdin().read_line(&mut String::new());
        }
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
