//! Where the program writes to, and where it reads answers from.

use std::io::{BufRead, IsTerminal, Write};

/// A terminal. Tests have one of their own.
pub trait Terminal {
    /// A line of a result, or of the program that runs.
    fn line(&self, text: &str);

    /// A line about a mistake, or about what was done.
    fn note(&self, text: &str);

    /// Asks for a line. It is `None` when there is no one to answer.
    fn ask(&self, prompt: &str) -> Option<String>;

    /// Waits for a time in seconds.
    fn sleep(&self, seconds: f64);
}

/// The terminal that the program was started in.
pub struct Console;

impl Terminal for Console {
    fn line(&self, text: &str) {
        // Who reads the lines can stop at any time.
        let _ = writeln!(std::io::stdout().lock(), "{text}");
    }

    fn note(&self, text: &str) {
        let _ = writeln!(std::io::stderr().lock(), "{text}");
    }

    fn ask(&self, prompt: &str) -> Option<String> {
        let input = std::io::stdin();
        if input.is_terminal() {
            let mut out = std::io::stderr().lock();
            let _ = write!(out, "{prompt}").and_then(|()| out.flush());
        }
        let mut line = String::new();
        match input.lock().read_line(&mut line) {
            Ok(count) if count > 0 => Some(line.trim_end_matches(['\r', '\n']).to_owned()),
            _ => None,
        }
    }

    fn sleep(&self, seconds: f64) {
        if let Ok(time) = std::time::Duration::try_from_secs_f64(seconds) {
            std::thread::sleep(time);
        }
    }
}
