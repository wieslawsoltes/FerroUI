//! The kinds of files with slides: presentations, templates, shows and themes.

use super::Presentation;
use ferroui_drawingml::theme::Theme;
use ferroui_openxml::xml::Node;
use ferroui_openxml::{ct, rel, relative_target, resolve_target, Element, Error, Ns, Package, Result};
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

    /// The macros of the file, `vbaProject.bin`.
    pub fn macros(&self) -> Option<Arc<[u8]>> {
        let uri = self.package().related(self.uri(), rel::VBA_PROJECT)?;
        self.package().part(&uri)?.data().ok()
    }

    /// Gives the file other macros, or takes them out of it. A signature of the old ones goes.
    pub fn set_macros(&mut self, data: Option<Arc<[u8]>>) {
        const PROJECT: &str = "/ppt/vbaProject.bin";
        let source = self.uri().to_owned();
        let content_type = self.file_kind().form(data.is_some()).1;
        let package = Arc::make_mut(&mut self.package);
        if let Some(part) = package.part_mut(&source) {
            part.set_content_type(content_type);
        }
        let uri = package.related(&source, rel::VBA_PROJECT);
        match data {
            Some(data) => {
                let uri = uri.unwrap_or_else(|| PROJECT.to_owned());
                package.rels_mut(&uri).retain(|_| false);
                package.add_related(&source, rel::VBA_PROJECT, &uri, ct::VBA_PROJECT, data);
            }
            None => {
                package.rels_mut(&source).retain(|relationship| &*relationship.rel_type != rel::VBA_PROJECT);
                uri.and_then(|uri| package.remove_part(&uri));
            }
        }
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
        self.file_of(package)
    }
}

/// The main part of a theme file, which leads to its theme and its masters.
const THEME_MANAGER: &str = "/theme/theme/themeManager.xml";
const THEME_MANAGER_TYPE: &str = "application/vnd.openxmlformats-officedocument.themeManager+xml";

impl Presentation {
    /// The theme of a master with its layouts as a file (`.thmx`), which the programs for documents
    /// and workbooks read too.
    pub fn save_theme(&self, master: usize) -> Result<Vec<u8>> {
        let mut design = self.clone();
        design.delete_slides(&(0..design.slide_count()).collect::<Vec<_>>());
        for index in (0..design.master_count()).rev().filter(|index| *index != master) {
            design.delete_master(index);
        }
        let (source, main) = (design.to_package(), design.uri().to_owned());
        let missing = || Error::MissingPart(main.as_str().into());
        let mut element = source.part(&main).ok_or_else(missing)?.element()?;
        const KEPT: [&str; 4] = ["sldMasterIdLst", "sldSz", "notesSz", "defaultTextStyle"];
        element.children.retain(|child| matches!(child, Node::Element(child) if KEPT.contains(&&*child.local)));

        // The parts have their places below another folder.
        let place = |uri: &str| match uri.eq_ignore_ascii_case(&main) {
            true => "/theme/presentation.xml".to_owned(),
            false => format!("/theme/{}", uri.strip_prefix("/ppt/").unwrap_or(uri).trim_start_matches('/')),
        };
        let mut package = Package::new();
        let mut open = vec![main.clone()];
        while let Some(uri) = open.pop() {
            let to = place(&uri);
            let Some(part) = source.part(&uri).filter(|_| package.part(&to).is_none()) else { continue };
            let is_main = uri == main;
            let data = if is_main { element.to_part().into() } else { part.data()? };
            let kind = if is_main { ct::PRESENTATION } else { part.content_type() };
            package.add_part(&to, kind, data);
            for relationship in source.rels(&uri).iter() {
                if is_main && &*relationship.rel_type != rel::SLIDE_MASTER {
                    continue;
                }
                let mut relationship = relationship.clone();
                if !relationship.external {
                    let target = resolve_target(&uri, &relationship.target);
                    relationship.target = relative_target(&to, &place(&target)).as_str().into();
                    open.push(target);
                }
                package.rels_mut(&to).insert(relationship);
            }
        }
        let theme = design.masters.first().map(|master| place(&master.theme_uri)).ok_or_else(missing)?;
        let manager = Element::new(Ns::A, "themeManager").to_part();
        package.add_related("/", rel::OFFICE_DOCUMENT, THEME_MANAGER, THEME_MANAGER_TYPE, manager);
        for (kind, uri) in [(rel::THEME, &*theme), (rel::OFFICE_DOCUMENT, "/theme/presentation.xml")] {
            package.rels_mut(THEME_MANAGER).add(kind, &relative_target(THEME_MANAGER, uri), false);
        }
        package.save()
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
        let bytes = bytes.into();
        if Presentation::is_old_file(&bytes) {
            return Ok(Self::Design(Box::new(Presentation::open(bytes)?)));
        }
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
    fn a_strict_file_has_the_same_content() {
        let mut document = Design::all()[2].build();
        document.insert_slide(1, 0, 1);
        assert!(!document.is_strict());
        document.set_strict(true);
        let file = document.save().unwrap();
        let package = Package::open(file.clone()).unwrap();
        assert!(package.is_strict());
        let text = |uri: &str| String::from_utf8(package.part(uri).unwrap().data().unwrap().to_vec()).unwrap();
        for part in package.parts().iter().filter(|part| part.content_type().contains("presentationml")) {
            let text = text(part.uri());
            assert!(text.contains("http://purl.oclc.org/ooxml/"), "{}", part.uri());
            for other in ["presentationml", "drawingml", "officeDocument"] {
                assert!(!text.contains(&format!("http://schemas.openxmlformats.org/{other}/")), "{}", part.uri());
            }
        }
        assert!(text(document.uri()).contains("conformance=\"strict\""));

        // It is opened in the usual form, and keeps its own one when it is saved.
        let mut again = Presentation::open(file).unwrap();
        assert!(again.is_strict() && !again.package().is_strict());
        assert!(again.slide(1) == document.slide(1) && again.master(0) == document.master(0));
        assert!(Package::open(again.save().unwrap()).unwrap().is_strict());
        let theme = Package::open(again.save_theme(0).unwrap()).unwrap();
        assert!(!theme.is_strict());
        again.set_strict(false);
        assert!(!Package::open(again.save().unwrap()).unwrap().is_strict());
    }

    #[test]
    fn a_theme_is_a_file_of_its_own() {
        let design = &Design::all()[2];
        let mut document = design.build();
        document.insert_slide(1, 0, 1);
        let package = Package::open(document.save_theme(0).unwrap()).unwrap();
        assert_eq!(package.main_document().as_deref(), Some(THEME_MANAGER));
        assert!(package.parts().iter().all(|part| part.uri().starts_with("/theme/")));
        assert!(package.parts().iter().all(|part| !part.content_type().contains("slide+xml")));
        for part in package.parts() {
            let parts = package.rels(part.uri()).iter().filter(|relationship| !relationship.external);
            for relationship in parts {
                assert!(package.part(&resolve_target(part.uri(), &relationship.target)).is_some(), "{relationship:?}");
            }
        }
        let Ok(ThemeFile::Design(back)) = ThemeFile::open(package.save().unwrap()) else { panic!("no design") };
        assert_eq!((back.master_count(), back.layout_count(0)), (1, document.layout_count(0)));
        assert_eq!(back.theme(0).name(), document.theme(0).name());
        assert_eq!(back.slide_size(), document.slide_size());
        let mut other = Presentation::new();
        assert!(other.apply_design(&back, &[0]));
        assert_eq!(other.theme(0).name(), document.theme(0).name());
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
        // Others take their place.
        let mut other = Presentation::new();
        assert!(other.macros().is_none());
        other.set_macros(Some(b"own".as_slice().into()));
        let other = Presentation::open(other.save_as(FileKind::Presentation, true).unwrap()).unwrap();
        assert_eq!(other.macros().as_deref(), Some(b"own".as_slice()));
        let mut none = other.clone();
        none.set_macros(None);
        assert!(!none.has_macros() && none.to_package().part("/ppt/vbaProject.bin").is_none());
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
