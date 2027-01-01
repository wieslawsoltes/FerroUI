//! Entrypoint for the native FerroUI setup wizard companion binary (`ferroui-setup-ui`).

#![forbid(unsafe_code)]

use ferroui_setup_core::probes::TargetFilter;
use ferroui_setup_ui::{launch_setup_ui, SetupUiOptions};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut opts = SetupUiOptions::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dry-run" => opts.dry_run = true,
            "--target" => {
                i += 1;
                if let Some(val) = args.get(i) {
                    if let Ok(t) = TargetFilter::parse(val) {
                        opts.targets.push(t);
                    }
                }
            }
            "--help" | "-h" => {
                println!("Usage: ferroui-setup-ui [--dry-run] [--target <desktop|browser|android|ios|headless>]");
                return;
            }
            _ => {}
        }
        i += 1;
    }
    launch_setup_ui(opts);
}
