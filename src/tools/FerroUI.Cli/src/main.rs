//! Entrypoint for the `ferroui` CLI binary.

#![forbid(unsafe_code)]

use std::process::ExitCode;

fn main() -> ExitCode {
    if let Ok(exe) = std::env::current_exe() {
        ferroui_setup_core::updater::cleanup_stale_old_binary(&exe);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match ferroui_cli::run(&args) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(1)
        }
    }
}
