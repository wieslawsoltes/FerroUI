//! `ferroui-vb`. An executable that it builds is this program as well, with a program of Visual Basic
//! behind it.

use ferroui_visualbasic_tool::{built_in, run, run_executable, Console};
use std::process::ExitCode;
use std::rc::Rc;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args_os().skip(1).map(|own| own.to_string_lossy().into_owned()).collect();
    let console = Rc::new(Console);
    let code = match built_in() {
        Some((executable, folder)) => run_executable(&executable, &folder, &arguments, console),
        None => run(&arguments, console),
    };
    ExitCode::from(code)
}
