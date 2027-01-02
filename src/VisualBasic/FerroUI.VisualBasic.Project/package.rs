//! The project in the packages of Office: `.xlsm`, `.docm` and `.pptm` files.

use crate::{ProjectError, VisualBasicProject};
use ferroui_openxml::{ct, rel, Package};

/// The kinds of files without macros, with those that have them.
const KINDS: [(&str, &str); 7] = [
    (ct::WORKBOOK, ct::WORKBOOK_MACRO),
    (ct::WORKBOOK_TEMPLATE, ct::WORKBOOK_MACRO_TEMPLATE),
    (ct::WORD_DOCUMENT, ct::WORD_MACRO_DOCUMENT),
    (ct::WORD_TEMPLATE, ct::WORD_MACRO_TEMPLATE),
    (ct::PRESENTATION, ct::PRESENTATION_MACRO),
    (ct::PRESENTATION_TEMPLATE, ct::PRESENTATION_MACRO_TEMPLATE),
    (ct::PRESENTATION_SHOW, ct::PRESENTATION_MACRO_SHOW),
];

/// The part of a package with its project.
fn part_of(package: &Package) -> Option<String> {
    let main = package.main_document()?;
    let related = package.related(&main, rel::VBA_PROJECT).filter(|uri| package.part(uri).is_some());
    related
        .or_else(|| package.parts().iter().find(|part| part.content_type() == ct::VBA_PROJECT).map(|part| part.uri().to_owned()))
}

/// Whether a package has macros.
pub fn has_project(package: &Package) -> bool {
    part_of(package).is_some()
}

/// The project of a package, if it has one.
pub fn project_of(package: &Package) -> Result<Option<VisualBasicProject>, ProjectError> {
    let Some(part) = part_of(package).and_then(|uri| package.part(&uri)) else { return Ok(None) };
    let bytes = part.data().map_err(|_| ProjectError::Damaged("the part with the macros"))?;
    VisualBasicProject::from_binary(&bytes).map(Some)
}

/// Stores a project in a package, or removes it. The package becomes one of the kind with macros, or
/// without them.
pub fn set_project(package: &mut Package, project: Option<&VisualBasicProject>) -> Result<(), ProjectError> {
    let bytes = project.map(VisualBasicProject::to_binary).transpose()?;
    set_project_bytes(package, bytes)
}

/// Stores the bytes of a project in a package, or removes it.
pub fn set_project_bytes(package: &mut Package, bytes: Option<Vec<u8>>) -> Result<(), ProjectError> {
    let main = package.main_document().ok_or(ProjectError::NotAProject)?;
    let found = part_of(package);
    let has_macros = bytes.is_some();
    match (bytes, found) {
        (Some(bytes), Some(uri)) => {
            // Signatures are of the old project.
            for name in signatures(package, &uri) {
                package.remove_part(&name);
            }
            if let Some(part) = package.part_mut(&uri) {
                part.set_data(bytes);
            }
        }
        (Some(bytes), None) => {
            let folder = main.rsplit_once('/').map_or("", |(folder, _)| folder);
            let uri = format!("{folder}/vbaProject.bin");
            package.add_part(&uri, ct::VBA_PROJECT, bytes);
            package.rels_mut(&main).add(rel::VBA_PROJECT, "vbaProject.bin", false);
        }
        (None, Some(uri)) => {
            let others: Vec<String> =
                package.rels(&uri).iter().map(|own| ferroui_openxml::resolve_target(&uri, &own.target)).collect();
            others.iter().for_each(|uri| drop(package.remove_part(uri)));
            package.remove_part(&uri);
            package.rels_mut(&main).retain(|own| own.rel_type != rel::VBA_PROJECT);
        }
        (None, None) => {}
    }
    if let Some(part) = package.part_mut(&main) {
        let own = part.content_type().to_owned();
        let kind = KINDS.iter().find(|(without, with)| own == if has_macros { *without } else { *with });
        if let Some((without, with)) = kind {
            part.set_content_type(if has_macros { with } else { without });
        }
    }
    Ok(())
}

/// The parts with the signatures of a project.
fn signatures(package: &Package, uri: &str) -> Vec<String> {
    let of_signature = package.rels(uri).iter().filter(|own| own.rel_type.contains("vbaProjectSignature"));
    of_signature.map(|own| ferroui_openxml::resolve_target(uri, &own.target)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ProjectModule;

    #[test]
    fn a_package_gets_and_loses_macros() -> Result<(), ProjectError> {
        let mut package = Package::new();
        package.add_part("/xl/workbook.xml", ct::WORKBOOK, b"<workbook/>".to_vec());
        package.rels_mut("/").add(rel::OFFICE_DOCUMENT, "xl/workbook.xml", false);
        assert_eq!(project_of(&package)?, None);
        let mut project = VisualBasicProject::new("VBAProject");
        project.modules.push(ProjectModule::standard("Module1", "Sub A()\nEnd Sub\n"));
        for _ in 0..2 {
            set_project(&mut package, Some(&project))?;
            let bytes = package.save().map_err(|_| ProjectError::TooLarge)?;
            let back = Package::open(bytes).map_err(|_| ProjectError::NotAProject)?;
            assert!(has_project(&back));
            assert_eq!(project_of(&back)?.map(|own| own.modules[0].code.clone()), Some("Sub A()\nEnd Sub\n".to_owned()));
            assert_eq!(
                back.part("/xl/workbook.xml").map(|part| part.content_type().to_owned()),
                Some(ct::WORKBOOK_MACRO.to_owned())
            );
        }
        set_project(&mut package, None)?;
        assert!(!has_project(&package) && package.rels("/xl/workbook.xml").is_empty());
        assert_eq!(package.part("/xl/workbook.xml").map(|part| part.content_type().to_owned()), Some(ct::WORKBOOK.to_owned()));
        Ok(())
    }
}
