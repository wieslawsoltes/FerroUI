use crate::props::*;
use crate::Str;
use ferroui_openxml::password::{self, HashAlgorithm};
use ferroui_openxml::units::{on_off, twips};
use ferroui_openxml::{schema, Element, Ns};

const W: Ns = Ns::W;

/// The settings of a document. They stay as the file has them; the functions read and change the
/// ones the program uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub element: Element,
}

named! {
    /// What can be done in a protected document.
    pub enum ProtectionKind {
        None = "none",
        ReadOnly = "readOnly",
        Comments = "comments",
        TrackedChanges = "trackedChanges",
        Forms = "forms",
    }
}

/// The protection of a document against editing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Protection {
    pub kind: Option<ProtectionKind>,
    pub enforced: bool,
    /// Only styles that are not locked can be used.
    pub formatting: bool,
    /// The algorithm, the hash, the salt (both in base 64) and the rounds of the password.
    pub password: Option<(Str, Str, Str, u32)>,
}

impl Protection {
    const ROUNDS: u32 = 100_000;

    /// The same protection, which only the password takes away.
    pub fn with_password(self, password: &str) -> Self {
        let algorithm = HashAlgorithm::Sha512;
        let salt = password::salt();
        let hash = password::hash(
            algorithm,
            &password::word_key(password),
            &salt,
            Self::ROUNDS,
        );
        Self {
            password: Some((
                algorithm.name().into(),
                password::to_base64(&hash).into(),
                password::to_base64(&salt).into(),
                Self::ROUNDS,
            )),
            ..self
        }
    }

    /// Whether the password takes the protection away; any one does when none was set.
    pub fn accepts(&self, password: &str) -> bool {
        let Some((algorithm, hash, salt, rounds)) = &self.password else {
            return true;
        };
        let known = (
            HashAlgorithm::parse(algorithm),
            password::from_base64(hash),
            password::from_base64(salt),
        );
        let (Some(algorithm), Some(hash), Some(salt)) = known else {
            return false;
        };
        // More rounds than any program asks for would only keep the user waiting.
        let rounds = (*rounds).min(10_000_000);
        [&password::word_key(password), password]
            .iter()
            .any(|text| password::hash(algorithm, text, &salt, rounds) == hash)
    }
}

impl Default for Settings {
    fn default() -> Self {
        let compat = |name: &str, value: &str| {
            Element::new(W, "compatSetting")
                .with_attr_ns(W, "name", name)
                .with_attr_ns(W, "uri", "http://schemas.microsoft.com/office/word")
                .with_attr_ns(W, "val", value)
        };
        let element = Element::new(W, "settings").with_children([
            Element::new(W, "zoom").with_attr_ns(W, "percent", "100"),
            Element::new(W, "defaultTabStop").with_attr_ns(W, "val", "720"),
            Element::new(W, "characterSpacingControl").with_attr_ns(W, "val", "doNotCompress"),
            Element::new(W, "compat").with_children([
                compat("compatibilityMode", "15"),
                compat("overrideTableStyleFontSizeAndJustification", "1"),
                compat("enableOpenTypeFeatures", "1"),
                compat("doNotFlipMirrorIndents", "1"),
                compat("differentiateMultirowTableHeaders", "1"),
                compat("useWord2013TrackBottomHyphenation", "0"),
            ]),
            Element::new(W, "decimalSymbol").with_attr_ns(W, "val", "."),
            Element::new(W, "listSeparator").with_attr_ns(W, "val", ","),
        ]);
        Self { element }
    }
}

impl Settings {
    pub fn value(&self, local: &str) -> Option<&str> {
        self.element.child_val(W, local)
    }

    /// A setting with everything in it.
    pub fn element(&self, local: &str) -> Option<&Element> {
        self.element.child(W, local)
    }

    /// The settings of equations, `m:mathPr`.
    pub fn math(&self) -> Option<&Element> {
        self.element.child(Ns::M, "mathPr")
    }

    /// A setting that is on or off.
    pub fn flag(&self, local: &str) -> bool {
        self.element
            .child(W, local)
            .is_some_and(|element| on_off(element.attr("val")))
    }

    /// Replaces a setting, or takes it away.
    pub fn set(&mut self, local: &str, element: Option<Element>) {
        self.element.children.retain(|node| {
            !matches!(node, ferroui_openxml::xml::Node::Element(child) if child.is(W, local))
        });
        if let Some(element) = element {
            self.element.push(element);
            schema::sort_children(&mut self.element);
        }
    }

    pub fn set_value(&mut self, local: &str, value: impl Into<Str>) {
        self.set(
            local,
            Some(Element::new(W, local).with_attr_ns(W, "val", value)),
        );
    }

    pub fn set_flag(&mut self, local: &str, on: bool) {
        self.set(local, on.then(|| Element::new(W, local)));
    }

    /// The distance of the tab stops a paragraph does not set itself, in twips.
    pub fn default_tab(&self) -> i32 {
        self.value("defaultTabStop")
            .and_then(twips)
            .filter(|tab| *tab > 0)
            .unwrap_or(720)
    }

    pub fn even_and_odd_headers(&self) -> bool {
        self.flag("evenAndOddHeaders")
    }

    pub fn mirror_margins(&self) -> bool {
        self.flag("mirrorMargins") || self.flag("bookFoldPrinting")
    }

    pub fn track_revisions(&self) -> bool {
        self.flag("trackRevisions")
    }

    /// The version of the program whose layout the document asks for: 15 for the current one, 12
    /// for a file that does not say.
    pub fn compatibility_mode(&self) -> u32 {
        self.compatibility("compatibilityMode")
            .and_then(|value| value.parse().ok())
            .unwrap_or(12)
    }

    /// A setting of the layout of other versions: the value of a `compatSetting`, or `1` for the
    /// element of this name.
    pub fn compatibility(&self, name: &str) -> Option<&str> {
        let compat = self.element.child(W, "compat")?;
        compat
            .children_named(W, "compatSetting")
            .find(|setting| setting.attr("name") == Some(name))
            .and_then(|setting| setting.attr("val"))
            .or_else(|| {
                compat
                    .child(W, name)
                    .map(|element| element.attr("val").unwrap_or("1"))
            })
    }

    pub fn compatibility_flag(&self, name: &str) -> bool {
        self.compatibility(name)
            .is_some_and(|value| on_off(Some(value)))
    }

    /// The properties of the footnotes or endnotes of the document.
    pub fn notes(&self, endnotes: bool) -> NoteProps {
        let Some(element) = self
            .element
            .child(W, if endnotes { "endnotePr" } else { "footnotePr" })
        else {
            return NoteProps::default();
        };
        NoteProps {
            position: element.child_val(W, "pos").and_then(NotePosition::parse),
            format: element.child_val(W, "numFmt").and_then(NumberFormat::parse),
            start: element
                .child_val(W, "numStart")
                .and_then(|value| value.parse().ok()),
            restart: element
                .child_val(W, "numRestart")
                .and_then(NoteRestart::parse),
        }
    }

    pub fn protection(&self) -> Protection {
        let Some(element) = self.element.child(W, "documentProtection") else {
            return Protection::default();
        };
        let text = |name: &str| element.attr(name).map(Str::from);
        let password = || {
            let hash = text("hashValue").or_else(|| text("hash"))?;
            let salt = text("saltValue")
                .or_else(|| text("salt"))
                .unwrap_or_default();
            let rounds = text("spinCount")
                .or_else(|| text("cryptSpinCount"))?
                .parse()
                .ok()?;
            let algorithm = text("algorithmName")
                .or_else(|| text("cryptAlgorithmSid"))
                .unwrap_or_default();
            Some((algorithm, hash, salt, rounds))
        };
        let on = |name: &str| element.attr(name).is_some_and(|value| on_off(Some(value)));
        Protection {
            kind: element.attr("edit").and_then(ProtectionKind::parse),
            enforced: on("enforcement"),
            formatting: on("formatting"),
            password: password(),
        }
    }

    pub fn set_protection(&mut self, protection: &Protection) {
        let Some(kind) = protection.kind.filter(|kind| *kind != ProtectionKind::None) else {
            self.set("documentProtection", None);
            return;
        };
        let mut element =
            Element::new(W, "documentProtection").with_attr_ns(W, "edit", kind.name());
        if protection.formatting {
            element.set_attr(W, "formatting", "1");
        }
        element.set_attr(
            W,
            "enforcement",
            if protection.enforced { "1" } else { "0" },
        );
        if let Some((algorithm, hash, salt, rounds)) = &protection.password {
            element.set_attr(W, "algorithmName", algorithm.clone());
            element.set_attr(W, "hashValue", hash.clone());
            element.set_attr(W, "saltValue", salt.clone());
            element.set_attr(W, "spinCount", rounds.to_string());
        }
        self.set("documentProtection", Some(element));
    }

    /// The languages that choose the fonts of the theme: Latin, East Asian, complex.
    pub fn theme_font_languages(&self) -> [Option<&str>; 3] {
        let element = self.element.child(W, "themeFontLang");
        ["val", "eastAsia", "bidi"].map(|name| element.and_then(|element| element.attr(name)))
    }

    /// The colour of the theme that a colour of the word processor stands for.
    pub fn color_mapping(&self, color: ThemeColor) -> &str {
        let (name, usual) = match color {
            ThemeColor::Background1 => ("bg1", "light1"),
            ThemeColor::Text1 => ("t1", "dark1"),
            ThemeColor::Background2 => ("bg2", "light2"),
            ThemeColor::Text2 => ("t2", "dark2"),
            other => return other.name(),
        };
        self.element
            .child(W, "clrSchemeMapping")
            .and_then(|mapping| mapping.attr(name))
            .unwrap_or(usual)
    }

    /// The characters a language does not allow at the start or the end of a line, where the
    /// document states them.
    pub fn line_break_rules(&self, at_end: bool) -> Option<&str> {
        let element = self.element.child(
            W,
            if at_end {
                "noLineBreaksAfter"
            } else {
                "noLineBreaksBefore"
            },
        )?;
        element.attr("val")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_protection_is_only_taken_away_by_its_password() {
        let protection = Protection {
            kind: Some(ProtectionKind::ReadOnly),
            enforced: true,
            ..Protection::default()
        };
        assert!(protection.accepts("anything"));
        let mut settings = Settings::default();
        settings.set_protection(&protection.with_password("open sesame"));
        let read = settings.protection();
        assert_eq!(read.kind, Some(ProtectionKind::ReadOnly));
        assert!(read.accepts("open sesame"));
        assert!(!read.accepts("open"));
        assert!(!read.accepts(""));
    }
}
