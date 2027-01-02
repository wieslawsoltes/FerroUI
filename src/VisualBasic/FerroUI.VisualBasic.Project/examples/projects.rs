//! Shows what is in projects, and checks that they come back the same when they are written.
//!
//! `cargo run -p ferroui-visualbasic-project --example projects -- vbaProject.bin Project1.vbp`. The
//! projects that are written again go to the folder in `CHECK_OUTPUT`, if there is one.

use ferroui_visualbasic_compiler::{compile, line_of};
use ferroui_visualbasic_project::VisualBasicProject;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path)?;
        let folder = Path::new(&path).parent().unwrap_or(Path::new("")).to_owned();
        let is_text = path.to_ascii_lowercase().ends_with(".vbp");
        let project = if is_text {
            VisualBasicProject::open(&bytes, &mut |file| std::fs::read(folder.join(file)).ok())?
        } else {
            VisualBasicProject::from_binary(&bytes)?
        };
        println!("{path}: {} ({:?}), code page {}", project.name, project.kind, project.code_page.0);
        for reference in &project.references {
            println!("  reference {} {:?} {}", reference.name, reference.version(), reference.description());
        }
        for module in &project.modules {
            println!(
                "  {:?} {}: {} lines, {} attributes",
                module.kind,
                module.name,
                module.code.lines().count(),
                module.attributes.len()
            );
        }
        let back = if is_text {
            let files = project.to_files("Project1");
            let mut read = |path: &str| files.iter().find(|(own, _)| own == path).map(|(_, content)| content.clone());
            VisualBasicProject::open(&files[0].1, &mut read)?
        } else {
            let bytes = project.to_binary()?;
            if let Some(folder) = std::env::var_os("CHECK_OUTPUT") {
                std::fs::write(Path::new(&folder).join(Path::new(&path).file_name().unwrap_or_default()), &bytes)?;
            }
            VisualBasicProject::from_binary(&bytes)?
        };
        println!("  written again: {}", if back == project { "the same" } else { "DIFFERENT" });
        let source = project.to_compiler(&[]);
        for problem in compile(&source).problems {
            let module = &source.modules[problem.module];
            let (line, column) = line_of(&module.text, problem.span.start);
            println!("  {}:{line}:{column}: {problem}", module.name);
        }
    }
    Ok(())
}
