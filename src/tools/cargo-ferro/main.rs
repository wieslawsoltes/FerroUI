#![forbid(unsafe_code)]

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cargo_ferro::run(&args) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("cargo-ferro: {message}");
            ExitCode::from(1)
        }
    }
}
