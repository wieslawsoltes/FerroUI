//! The kinds of files with slides: presentations, templates, shows and themes.

use super::Presentation;
use ferroui_drawingml::theme::Theme;
use ferroui_openxml::{ct, rel, Error, Package, Result};
use std::sync::Arc;

/// What a file with slides is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FileKind {
    #[default]
    Presentation,
    /// A presentation that others begin with.
    Template,
    /// A presentation that is shown when it is opened.
    Show,
}

const KINDS: [(FileKind, [(&str, &str); 2]); 3] = [
    (FileKind::Presentation, [("pptx", ct::PRESENTATION), ("pptm", ct::PRESENTATION_MACRO)]),
    (FileKind::Template, [("potx", ct::PRESENTATION_TEMPLATE), ("potm", ct::PRESENTATION_MACRO_TEMPLATE)]),
    (FileKind::Show, [("ppsx", ct::PRESENTATION_SHOW), ("ppsm", ct::PRESENTATION_MACRO_SHOW)]),
];

impl FileKind {
    /// The kind of files with an extension, and whether they can have macros.
    pub fn of_extension(extension: &str) -> Option<(Self, bool)> {
        let extension = extension.to_ascii_lowercase();
        KINDS.iter().find_map(|(kind, forms)| {
            let form = forms.iter().position(|(known, _)| *known == extension)?;
            Some((*kind, form == 1))
        })
    }

    fn form(self, has_macros: bool) -> (&'static str, &'static str) {
        let forms = KINDS.iter().find(|(kind, _)| *kind == self).map_or(KINDS[0].1, |(_, forms)| *forms);
        forms[usize::from(has_macros)]
    }

    /// The extension of files of the kind.
    pub fn extension(self, has_macros: bool) -> &'static str {
        self.form(has_macros).0
    }
}

impl Presentation {
    /// What kind of file the presentation is from.
    pub fn file_kind(&self) -> FileKind {
        let content_type = self.package().part(self.uri()).map(|part| part.content_type().to_owned());
        let is_it = |forms: &[(&str, &str); 2]| forms.iter().any(|(_, known)| Some(*known) == content_type.as_deref());
        KINDS.iter().find(|(_, forms)| is_it(forms)).map_or(FileKind::Presentation, |(kind, _)| *kind)
    }

    pub fn has_macros(&self) -> bool {
        self.package().rels(self.uri()).of_type(rel::VBA_PROJECT).is_some()
    }

    /// The file, as one of another kind. Macros go when the kind has none.
    pub fn save_as(&self, kind: FileKind, with_macros: bool) -> Result<Vec<u8>> {
        let mut package = self.to_package();
        if !with_macros {
            while let Some(project) = package.related(self.uri(), rel::VBA_PROJECT) {
                package.remove_part(&project);
                package.rels_mut(self.uri()).retain(|relationship| &*relationship.rel_type != rel::VBA_PROJECT);
            }
        }
        if let Some(part) = package.part_mut(self.uri()) {
            part.set_content_type(kind.form(with_macros).1);
        }
        self.file_of(&package)
    }
}

/// What a file gives to a presentation that gets its theme.
pub enum ThemeFile {
    /// A presentation, a template or an Office theme with masters and layouts.
    Design(Box<Presentation>),
    /// Only colors, fonts and effects.
    Theme(Arc<Theme>),
}

impl ThemeFile {
    /// Reads a presentation, a template or a `.thmx` file.
    pub fn open(bytes: impl Into<Arc<[u8]>>) -> Result<Self> {
        let package = Package::open(bytes)?;
        let kind_of = |uri: &str| package.part(uri).map(|part| part.content_type().to_owned());
        let is_presentation = |kind: &str| KINDS.iter().any(|(_, forms)| forms.iter().any(|(_, known)| *known == kind));
        let main = package.main_document();
        if main.as_deref().and_then(kind_of).is_some_and(|kind| is_presentation(&kind)) {
            return Ok(Self::Design(Box::new(Presentation::from_package(package)?)));
        }
        // The main part of a theme file leads to the theme. Its masters are in a presentation beside it.
        let theme = main.and_then(|main| package.related(&main, rel::THEME));
        let beside = package.parts().iter().find(|part| is_presentation(part.content_type()));
        if let Some(uri) = beside.map(|part| part.uri().to_owned()) {
            let design = Presentation::from_part(package.clone(), &uri)?;
            if design.master_count() > 0 {
                return Ok(Self::Design(Box::new(design)));
            }
        }
        let theme = theme.or_else(|| {
            let part = package.parts().iter().find(|part| part.content_type() == ct::THEME)?;
            Some(part.uri().to_owned())
        });
        let part = theme.and_then(|uri| package.part(&uri)).ok_or_else(|| Error::MissingPart("theme1.xml".into()))?;
        Ok(Self::Theme(Arc::new(Theme::parse(&part.data()?)?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Design;

    #[test]
    fn a_file_gets_another_kind() {
        let document = Presentation::new();
        assert_eq!((document.file_kind(), document.has_macros()), (FileKind::Presentation, false));
        for extension in ["pptx", "POTX", "ppsx"] {
            let (kind, with_macros) = FileKind::of_extension(extension).unwrap();
            assert_eq!(kind.extension(with_macros), extension.to_ascii_lowercase());
            let saved = Presentation::open(document.save_as(kind, with_macros).unwrap()).unwrap();
            assert_eq!(saved.file_kind(), kind);
            assert_eq!(saved.slide_count(), document.slide_count());
        }
        assert_eq!(FileKind::of_extension("thmx"), None);
    }

    #[test]
    fn macros_go_with_a_kind_that_has_none() {
        let mut package = Presentation::new().to_package();
        let uri = Presentation::new().uri().to_owned();
        package.add_related(&uri, rel::VBA_PROJECT, "/ppt/vbaProject.bin", ct::VBA_PROJECT, b"macros".to_vec());
        package.part_mut(&uri).unwrap().set_content_type(ct::PRESENTATION_MACRO);
        let document = Presentation::from_package(package).unwrap();
        assert!(document.has_macros());
        let kept = Presentation::open(document.save_as(FileKind::Show, true).unwrap()).unwrap();
        assert!(kept.has_macros() && kept.file_kind() == FileKind::Show);
        let gone = Presentation::open(document.save_as(FileKind::Presentation, false).unwrap()).unwrap();
        assert!(!gone.has_macros() && gone.package().part("/ppt/vbaProject.bin").is_none());
    }

    /// A theme file as Office writes one: a part that leads to the theme, and a presentation.
    fn theme_file(design: &Design, with_masters: bool) -> Vec<u8> {
        let mut package = design.build().to_package();
        let uri = design.build().uri().to_owned();
        let theme = package.parts().iter().find(|part| part.content_type() == ct::THEME).unwrap();
        let theme_uri = theme.uri().to_owned();
        package.rels_mut("/").retain(|relationship| &*relationship.rel_type != rel::OFFICE_DOCUMENT);
        let manager = "application/vnd.openxmlformats-officedocument.themeManager+xml";
        let data = br#"<a:themeManager xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"/>"#;
        package.add_related("/", rel::OFFICE_DOCUMENT, "/theme/theme/themeManager.xml", manager, data.to_vec());
        package.rels_mut("/theme/theme/themeManager.xml").add(rel::THEME, &theme_uri, false);
        if !with_masters {
            package.remove_part(&uri);
        }
        package.save().unwrap()
    }

    #[test]
    fn theme_files_give_their_design() {
        let design = &Design::all()[2];
        let ThemeFile::Design(found) = ThemeFile::open(theme_file(design, true)).unwrap() else {
            panic!("the masters are found")
        };
        assert_eq!(found.theme(0).colors, design.build().theme(0).colors);
        let ThemeFile::Theme(theme) = ThemeFile::open(theme_file(design, false)).unwrap() else { panic!() };
        assert_eq!(theme.colors, design.build().theme(0).colors);
        assert!(matches!(ThemeFile::open(Presentation::new().save().unwrap()), Ok(ThemeFile::Design(_))));
        assert!(ThemeFile::open(b"no file".to_vec()).is_err());
    }
}
