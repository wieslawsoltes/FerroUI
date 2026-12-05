//! The check of web fonts (#1205) as a program over the Vello backend: prints one line per check
//! (`WEBFONTS vello PASS|FAIL ...`) and exits with 1 when one failed. Built for
//! wasm32-unknown-emscripten it is the check of the browser: the page of wwwroot/ calls the export
//! `webFontsCheck` of the module, which answers the lines, and keeps them in
//! `globalThis.webFontsReport` for browser-check.mjs.

#![cfg_attr(target_os = "emscripten", no_main)]

use ferroui_web_fonts_platform_tests::{report, run, Outcome};
use std::rc::Rc;

fn check() -> (String, bool) {
    let outcomes: Vec<Outcome> =
        run(Rc::new(ferroui_vello::FontManagerImpl::new()), Rc::new(ferroui_harfbuzz::HarfBuzzTextShaper::new()));
    (report("vello", &outcomes) + "WEBFONTS DONE\n", outcomes.iter().all(|outcome| outcome.passed))
}

/// Runs the check in the page: the lines of the check.
#[cfg(target_os = "emscripten")]
#[wasm_bindgen::prelude::wasm_bindgen(js_name = webFontsCheck)]
pub fn web_fonts_check() -> String {
    check().0
}

#[cfg(not(target_os = "emscripten"))]
fn main() {
    let (lines, passed) = check();
    print!("{lines}");
    if !passed {
        std::process::exit(1);
    }
}
