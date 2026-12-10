//! `ferroui-capi-gen`: the generator of the C ABI (docs/c-abi-generator.md).
//!
//! ```text
//! ferroui-capi-gen extract  [--root <dir>] [--check] [--summary <file>]
//! ferroui-capi-gen coverage [--root <dir>] [--crate <name>] [--list <status,...>]
//! ```

use ferroui_capi_gen::facts::Facts;
use ferroui_capi_gen::items::Status;
use ferroui_capi_gen::{coverage, model, workspace};
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage:
  ferroui-capi-gen extract  [--root <dir>] [--check] [--summary <file>]
      writes the crate files and ID tables of the model (bindings/model/), or with --check
      fails when one is stale; --summary writes what scripts/generate_api_model.py reads
  ferroui-capi-gen coverage [--root <dir>] [--crate <name>] [--list <status,...>]
      the coverage of the public API by the C ABI, per crate; --list prints the items with
      one of the statuses (generated, covered, exportable, pending, excluded) and the reasons";

struct Options {
    command: String,
    root: PathBuf,
    check: bool,
    summary: Option<PathBuf>,
    only_crate: Option<String>,
    list: Option<Vec<Status>>,
}

fn parse() -> Result<Options, String> {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or(USAGE)?;
    let mut options = Options {
        command,
        root: workspace::default_root(),
        check: false,
        summary: None,
        only_crate: None,
        list: None,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => {
                options.root = PathBuf::from(args.next().ok_or("--root needs a directory")?)
            }
            "--check" => options.check = true,
            "--summary" => {
                options.summary = Some(PathBuf::from(args.next().ok_or("--summary needs a file")?))
            }
            "--crate" => options.only_crate = Some(args.next().ok_or("--crate needs a name")?),
            "--list" => {
                let names = args.next().ok_or("--list needs statuses")?;
                let mut statuses = Vec::new();
                for name in names.split(',') {
                    let status = Status::ALL
                        .into_iter()
                        .find(|status| status.name() == name)
                        .ok_or_else(|| format!("{name} is not a status"))?;
                    statuses.push(status);
                }
                options.list = Some(statuses);
            }
            "-h" | "--help" => return Err(USAGE.to_string()),
            other => return Err(format!("unexpected argument `{other}`\n{USAGE}")),
        }
    }
    options.root = options
        .root
        .canonicalize()
        .map_err(|error| format!("{}: {error}", options.root.display()))?;
    Ok(options)
}

fn run(options: &Options) -> Result<bool, String> {
    match options.command.as_str() {
        "extract" => {
            let extraction = model::extract(&options.root)?;
            for note in &extraction.notes {
                eprintln!("note: {note}");
            }
            let changed = extraction.write(&options.root, options.check)?;
            for path in &changed {
                println!("{} {path}", if options.check { "stale:" } else { "wrote" });
            }
            if let Some(path) = &options.summary {
                let facts = Facts::read(&options.root)?;
                let text = extraction.summary(&facts).compact();
                std::fs::write(path, text)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
            }
            Ok(!options.check || changed.is_empty())
        }
        "coverage" => {
            let extraction = model::extract(&options.root)?;
            print!(
                "{}",
                coverage::report(
                    &extraction,
                    options.only_crate.as_deref(),
                    options.list.as_deref()
                )
            );
            Ok(true)
        }
        other => Err(format!("unknown command `{other}`\n{USAGE}")),
    }
}

fn main() -> ExitCode {
    let options = match parse() {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    match run(&options) {
        Ok(true) => ExitCode::SUCCESS,
        // A stale file in check mode.
        Ok(false) => ExitCode::from(3),
        Err(message) => {
            eprintln!("ferroui-capi-gen: {message}");
            ExitCode::FAILURE
        }
    }
}
