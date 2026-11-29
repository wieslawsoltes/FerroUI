//! The check of web fonts (#1205) as a program over the Vello backend: prints one line per check
//! (`WEBFONTS vello PASS|FAIL ...`) and exits with 1 when one failed. Built for
//! wasm32-unknown-emscripten it is the check of the browser: the page of wwwroot/ runs it and
//! keeps the lines in `globalThis.webFontsReport`.

use ferroui_web_fonts_platform_tests::{report, run};
use std::rc::Rc;

fn main() {
    let outcomes = run(Rc::new(ferroui_vello::FontManagerImpl::new()), Rc::new(ferroui_harfbuzz::HarfBuzzTextShaper::new()));
    print!("{}", report("vello", &outcomes));
    println!("WEBFONTS DONE");
    if !outcomes.iter().all(|outcome| outcome.passed) {
        std::process::exit(1);
    }
}
