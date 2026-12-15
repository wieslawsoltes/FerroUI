//! `ferroui-capi-gen`: the generator of the C ABI (docs/c-abi-generator.md).
//!
//! ```text
//! ferroui-capi-gen extract  [--root <dir>] [--check] [--summary <file>] [--full-model <dir>]
//! ferroui-capi-gen coverage [--root <dir>] [--crate <name>] [--list <status,...>] [--json <file>]
//! ```

use ferroui_capi_gen::facts::Facts;
use ferroui_capi_gen::items::Status;
use ferroui_capi_gen::{coverage, model, workspace};
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage:
  ferroui-capi-gen extract  [--root <dir>] [--check] [--summary <file>] [--full-model <dir>]
      writes the generated C ABI (the area crates, their headers, the ID tables of
      bindings/model/ids/), or with --check fails when the generated ABI would change;
      --summary writes what scripts/generate_api_model.py reads; --full-model writes the
      model of every item of every crate (documentation and files included, not committed)
  ferroui-capi-gen coverage [--root <dir>] [--crate <name>] [--list <status,...>] [--json <file>]
      the coverage of the public API by the C ABI, per crate; --list prints the items with
      one of the statuses (generated, covered, exportable, pending, excluded) and the reasons;
      --json writes the machine-readable report that scripts/capi/coverage_gate.py checks";

struct Options {
    command: String,
    root: PathBuf,
    check: bool,
    summary: Option<PathBuf>,
    full_model: Option<PathBuf>,
    only_crate: Option<String>,
    list: Option<Vec<Status>>,
    json_out: Option<PathBuf>,
}

fn parse() -> Result<Options, String> {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or(USAGE)?;
    let mut options = Options {
        command,
        root: workspace::default_root(),
        check: false,
        summary: None,
        full_model: None,
        only_crate: None,
        list: None,
        json_out: None,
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
            "--full-model" => {
                options.full_model = Some(PathBuf::from(
                    args.next().ok_or("--full-model needs a directory")?,
                ))
            }
            "--crate" => options.only_crate = Some(args.next().ok_or("--crate needs a name")?),
            "--json" => {
                options.json_out = Some(PathBuf::from(args.next().ok_or("--json needs a file")?))
            }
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
            if options.check && !changed.is_empty() {
                eprintln!(
                    "the generated C ABI changes with this code (a function, C struct or ID is added, removed or \
                     changed): write it again with\n    python3 scripts/generate_api_model.py\nfrom the root of the \
                     checkout (it runs this tool with cargo; nothing of the workspace is built), and commit the files \
                     above. CI also uploads them as the artifact `generated-c-abi`."
                );
            }
            if let Some(directory) = &options.full_model {
                let count = extraction.write_full_model(directory)?;
                eprintln!("the model of {count} crates is in {}", directory.display());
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
            if let Some(path) = &options.json_out {
                if let Some(parent) = path.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent)
                            .map_err(|error| format!("{}: {error}", parent.display()))?;
                    }
                }
                let text = coverage::report_json(&extraction, options.only_crate.as_deref()).lines();
                std::fs::write(path, text)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
            }
            if options.json_out.is_none() || options.list.is_some() {
                print!(
                    "{}",
                    coverage::report(
                        &extraction,
                        options.only_crate.as_deref(),
                        options.list.as_deref()
                    )
                );
            }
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
