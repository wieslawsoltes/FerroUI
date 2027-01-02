//! Opens a presentation and writes it as a file of today, which turns those of PowerPoint 97 to 2003
//! into the new format.
//!
//! `cargo run --release -p ferroui-presentation --example convert -- old.ppt new.pptx [password]`
//!
//! It also says what is not valid in the new file, which should be nothing.

use ferroui_openxml::{resolve_target, schema, Ns, Package};
use ferroui_presentation::model::Presentation;

/// Prints what is wrong in the parts of a package, and the relationships that lead to nothing.
fn check(package: &Package) -> Result<(), Box<dyn std::error::Error>> {
    for part in package.parts() {
        let uri = part.uri();
        for relationship in package.rels(uri).iter().filter(|relationship| !relationship.external) {
            let target = resolve_target(uri, &relationship.target);
            if package.part(&target).is_none() {
                println!("{uri} leads to {target}, which is not there");
            }
        }
        if !part.content_type().ends_with("+xml") || uri.starts_with("/docProps/") {
            continue;
        }
        let element = part.element()?;
        for issue in schema::validate(&element, 10) {
            println!("{uri}: {issue:?}");
        }
        let relationships = package.rels(uri);
        element.visit(&mut |element| {
            for attribute in element.attributes.iter().filter(|attribute| attribute.ns == Ns::R) {
                if !attribute.value.is_empty() && relationships.get(&attribute.value).is_none() {
                    println!("{uri}: {} has no target", attribute.value);
                }
            }
        });
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [from, to, password @ ..] = &arguments[..] else {
        return Err("the arguments are the file, the new file, and the password if there is one".into());
    };
    let bytes = std::fs::read(from)?;
    let mut presentation = match password.first() {
        Some(password) => Presentation::open_with_password(&bytes, password)?,
        None => Presentation::open(bytes)?,
    };
    presentation.set_password(None);
    let bytes = presentation.to_package().save()?;
    check(&Package::open(bytes.clone())?)?;
    std::fs::write(to, bytes)?;
    Ok(())
}
