//! Double-click entry point. The public service address and trusted CA ship together.
use std::process::ExitCode;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    if let Err(error) = ripple_cli::run_email().await {
        ripple_cli::report_connection_error(&error);
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
