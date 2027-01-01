//! The style sheet, which tells word processors what the styles, the lists and the sections are.

use super::css::{self, Css};
use super::paragraph::Around;
use super::Writer;
use crate::html::read::CLASSES;
use crate::props::*;
use crate::{Str, Style, StyleKind};
use std::fmt::Write;
use std::sync::Arc;

/// The class of Word for one of its own styles.
fn word_class(name: &str) -> Option<Str> {
    if name.eq_ignore_ascii_case("Normal") {
        return Some("MsoNormal".into());
    }
    if let Some(number) = name.strip_prefix("toc ") {
        if matches!(number.as_bytes(), [b'1'..=b'9']) {
            return Some(format!("MsoToc{number}").as_str().into());
        }
    }
    CLASSES
        .iter()
        .find(|(_, known, _)| known.eq_ignore_ascii_case(name))
        .map(|(class, ..)| (*class).into())
}

impl Writer<'_, '_> {
    /// The class of a style, which has a rule from now on.
    pub(super) fn class_of(&mut self, id: &Str) -> Option<Str> {
        if let Some(known) = self.classes.get(id) {
            return known.clone();
        }
        let styles = self.resolver.styles().clone();
        let found = styles.get(id).filter(|style| {
            style.kind == StyleKind::Paragraph
                || style.kind == StyleKind::Character && !style.default
        });
        let class = found.map(|style| {
            word_class(&style.name).unwrap_or_else(|| {
                let name: String = id.chars().filter(char::is_ascii_alphanumeric).collect();
                let is_usable = name.len() >= 2
                    && name.as_bytes()[0].is_ascii_alphabetic()
                    && !name.starts_with("Mso");
                let is_new = || {
                    !self
                        .classes
                        .values()
                        .flatten()
                        .any(|known| **known == *name)
                };
                if is_usable && is_new() {
                    name.as_str().into()
                } else {
                    format!("Style{}", self.classes.len() + 1).as_str().into()
                }
            })
        });
        self.classes.insert(id.clone(), class.clone());
        if let Some(base) = found.and_then(|style| style.based_on.as_ref()) {
            self.class_of(base);
        }
        class
    }

    /// Writes the sizes of the pages, which browsers know, too.
    pub(super) fn page_rules(&self, out: &mut String) {
        for (index, (_, props)) in self.document.sections().iter().enumerate() {
            page_rule(out, index + 1, props);
        }
    }

    /// Writes the style sheet.
    pub(super) fn sheet(&mut self, out: &mut String) {
        let styles = self.resolver.styles().clone();
        if let Some(normal) = styles.default_style(StyleKind::Paragraph) {
            self.class_of(&normal.id);
        }
        for style in styles.iter() {
            if let Some(Some(class)) = self.classes.get(&style.id).cloned() {
                self.style_rule(out, style, &class);
            }
        }
        self.list_rules(out);
    }

    fn style_rule(&mut self, out: &mut String, style: &Arc<Style>, class: &Str) {
        let mut css = Css::default();
        let quoted = |name: &str| {
            let name: String = name
                .chars()
                .filter(|char| !matches!(char, '"' | '\\' | '<' | '\n' | '\r'))
                .collect();
            format!("\"{name}\"")
        };
        let level = style.heading_level();
        let tag = level.filter(|level| *level <= 6);
        if !class.starts_with("Mso") && tag.is_none() {
            css.add("mso-style-name", &quoted(&style.name));
        }
        let styles = self.resolver.styles().clone();
        let name_of = |id: &Option<Str>| {
            id.as_ref()
                .and_then(|id| styles.get(id))
                .map(|style| quoted(&style.name))
        };
        if let Some(parent) = name_of(&style.based_on) {
            css.add("mso-style-parent", &parent);
        }
        if let Some(next) = name_of(&style.next) {
            css.add("mso-style-next", &next);
        }
        let selector = if style.kind == StyleKind::Character {
            let props = Arc::new(RunProps {
                style: Some(style.id.clone()),
                ..RunProps::default()
            });
            let format = self.resolver.paragraph(&Arc::default(), None);
            let (base, ..) = self.base(&format);
            let look = self.resolver.run(&props, &format);
            let (own, tags) = css::run(&self.resolver, &look, &base, None, false);
            css.extend(&own.0);
            for tag in tags {
                match tag {
                    "b" => css.add("font-weight", "bold"),
                    "i" => css.add("font-style", "italic"),
                    "u" => css.add("text-decoration", "underline"),
                    "s" => css.add("text-decoration", "line-through"),
                    "sup" => css.add("vertical-align", "super"),
                    "sub" => css.add("vertical-align", "sub"),
                    _ => css.add("text-decoration", "line-through double"),
                }
            }
            if &**class == "MsoHyperlink" {
                "a:link, span.MsoHyperlink".to_owned()
            } else {
                format!("span.{class}")
            }
        } else {
            let props = Arc::new(ParagraphProps {
                style: Some(style.id.clone()),
                ..ParagraphProps::default()
            });
            let format = self.resolver.paragraph(&props, None);
            let (base, own, heading) = self.base(&format);
            let size = base.size.unwrap_or(20);
            // Headings stay with what is below them unless their style says something else.
            let usual = ParagraphProps {
                keep_next: tag.map(|_| true),
                ..ParagraphProps::default()
            };
            css.extend(
                &self
                    .paragraph_css(&format.props, &usual, size, Around::default())
                    .0,
            );
            css.extend(if tag.is_some() { &heading } else { &own });
            match tag {
                Some(level) => format!("h{level}"),
                None => format!("p.{class}, li.{class}, div.{class}"),
            }
        };
        out.push_str(&selector);
        out.push_str("\n\t{");
        out.push_str(&css.0);
        out.push_str(";}\n");
    }
}

/// The paper of a section.
fn page_rule(out: &mut String, number: usize, props: &SectionProps) {
    let mut css = Css::default();
    let (size, margins) = (props.size(), props.page_margins());
    let lengths = |css: &mut Css, name: &str, all: &[i32]| {
        css.name(name);
        for (index, twips) in all.iter().enumerate() {
            if index > 0 {
                css.0.push(' ');
            }
            css::points(&mut css.0, f64::from(*twips) / 20.0);
        }
    };
    lengths(&mut css, "size", &[size.width, size.height]);
    if size.landscape {
        css.add("mso-page-orientation", "landscape");
    }
    lengths(
        &mut css,
        "margin",
        &[margins.top, margins.right, margins.bottom, margins.left],
    );
    css.points("mso-header-margin", margins.header);
    css.points("mso-footer-margin", margins.footer);
    if margins.gutter != 0 {
        css.points("mso-gutter-margin", margins.gutter);
    }
    if let Some(columns) = props.columns.as_ref().filter(|columns| columns.count > 1) {
        let _ = write!(css.0, ";mso-columns:{} even ", columns.count);
        css::points(&mut css.0, f64::from(columns.space) / 20.0);
    }
    if props.title_page == Some(true) {
        css.add("mso-title-page", "yes");
    }
    let _ = writeln!(
        out,
        "@page WordSection{number}\n\t{{{};}}\ndiv.WordSection{number}\n\t{{page:WordSection{number};}}",
        css.0
    );
}
