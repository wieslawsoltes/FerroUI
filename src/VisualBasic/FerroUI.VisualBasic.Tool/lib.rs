//! The command line compiler of Visual Basic for FerroUI, as functions. The program `ferroui-vb` is
//! [`run`] with the arguments of its command line.
//!
//! ```no_run
//! use ferroui_visualbasic_tool::{run, Console};
//! use std::rc::Rc;
//!
//! let code = run(&["check".to_owned(), "Project1.vbp".to_owned()], Rc::new(Console));
//! ```

#![forbid(unsafe_code)]

mod commands;
mod load;
mod program;
mod terminal;
#[cfg(test)]
mod tests;

pub use commands::run;
pub use program::{built_in, run_executable};
pub use terminal::{Console, Terminal};
