//! The styles of a page: headings, and the classes that Word makes of its styles.

use super::{elements, Level, Look, Reader};
use crate::exchange::{beside_style, Beside};
use crate::html::css::sheet::Sheet;
use crate::html::tree::{Element, Kind, NodeId, Tree, ROOT};
use crate::props::*;
use crate::{Str, Style, StyleKind, Styles};
use rustc_hash::FxHashSet;
use std::rc::Rc;
use std::sync::Arc;

/// An element that shows how the text of a style looks. It is in no other.
#[derive(Debug)]
pub(super) struct Example {
    name: String,
    node: NodeId,
    is_character: bool,
    parent: Option<String>,
    next: Option<String>,
    /// The element looks like this also without a style sheet.
    has_look: bool,
}

/// The names of the styles of the program by the classes of Word, without the number at their
/// ends, and whether they are for characters.
pub(in crate::html) const CLASSES: [(&str, &str, bool); 29] = [
    ("MsoTitle", "Title", false),
    ("MsoSubtitle", "Subtitle", false),
    ("MsoQuote", "Quote", false),
    ("MsoIntenseQuote", "Intense Quote", false),
    ("MsoNoSpacing", "No Spacing", false),
    ("MsoListParagraph", "List Paragraph", false),
    ("MsoListParagraphCxSpFirst", "List Paragraph", false),
    ("MsoListParagraphCxSpMiddle", "List Paragraph", false),
    ("MsoListParagraphCxSpLast", "List Paragraph", false),
    ("MsoHeader", "header", false),
    ("MsoFooter", "footer", false),
    ("MsoCaption", "caption", false),
    ("MsoFootnoteText", "footnote text", false),
    ("MsoEndnoteText", "endnote text", false),
    ("MsoCommentText", "annotation text", false),
    ("MsoBodyText", "Body Text", false),
    ("MsoPlainText", "Plain Text", false),
    ("MsoTocHeading", "TOC Heading", false),
    ("MsoFootnoteReference", "footnote reference", true),
    ("MsoEndnoteReference", "endnote reference", true),
    ("MsoHyperlink", "Hyperlink", true),
    ("MsoHyperlinkFollowed", "FollowedHyperlink", true),
    ("MsoPageNumber", "page number", true),
    ("MsoSubtleEmphasis", "Subtle Emphasis", true),
    ("MsoIntenseEmphasis", "Intense Emphasis", true),
    ("MsoSubtleReference", "Subtle Reference", true),
    ("MsoIntenseReference", "Intense Reference", true),
    ("MsoBookTitle", "Book Title", true),
    ("MsoCommentReference", "annotation reference", true),
];

/// The style that a class of Word stands for.
fn word_class(class: &str) -> Option<(String, bool)> {
    if !class.starts_with("Mso") {
        return None;
    }
    if class == "MsoNormal" {
        return Some(("Normal".to_owned(), false));
    }
    if let Some(number) = class.strip_prefix("MsoToc") {
        if matches!(number.as_bytes(), [b'1'..=b'9']) {
            return Some((format!("toc {number}"), false));
        }
    }
    CLASSES
        .iter()
        .find(|(known, _, _)| *known == class)
        .map(|(_, name, is_character)| ((*name).to_owned(), *is_character))
}

/// The style that the first known class of an element stands for.
fn style_of_class(class: &str, sheet: &Sheet<'_>) -> Option<(String, bool)> {
    class.split_ascii_whitespace().take(8).find_map(|class| {
        sheet
            .styles
            .get(class)
            .filter(|style| !style.is_table)
            .map(|style| (style.name.to_string(), style.is_character))
            .or_else(|| word_class(class))
    })
}

/// The style that a tag stands for.
fn style_of_tag(element: &Element<'_>) -> Option<String> {
    Some(match &*element.name {
        "h1" => "heading 1".to_owned(),
        "h2" => "heading 2".to_owned(),
        "h3" => "heading 3".to_owned(),
        "h4" => "heading 4".to_owned(),
        "h5" => "heading 5".to_owned(),
        "h6" => "heading 6".to_owned(),
        "pre" | "listing" | "xmp" | "plaintext" => "HTML Preformatted".to_owned(),
        "div" | "p" if element.attr("role") == Some("heading") => {
            let level: u8 = element.attr("aria-level")?.trim().parse().ok()?;
            format!("heading {}", level.clamp(1, 9))
        }
        _ => return None,
    })
}

/// Adds an element for each style that the page uses.
pub(super) fn add_examples(tree: &mut Tree<'_>, sheet: &Sheet<'_>) -> Vec<Example> {
    let mut wanted: Vec<(String, String, String, bool)> = Vec::new();
    let mut names: FxHashSet<String> = FxHashSet::default();
    let mut classes: FxHashSet<String> = FxHashSet::default();
    let mut has_links = false;
    let normal = sheet
        .styles
        .iter()
        .find(|(_, style)| style.name == "Normal")
        .map_or("MsoNormal", |(class, _)| class);
    names.insert("normal".to_owned());
    wanted.push(("Normal".into(), "p".into(), normal.into(), false));
    for (_, element) in elements(tree) {
        has_links |= &*element.name == "a" && element.attr("href").is_some();
        let class = element.attr("class").unwrap_or("");
        let by_class = if class.is_empty() || classes.contains(class) {
            None
        } else {
            classes.insert(class.to_owned());
            style_of_class(class, sheet)
        };
        if let Some((name, is_character)) = by_class {
            if names.insert(name.to_ascii_lowercase()) {
                let tag = match &*element.name {
                    _ if is_character => "span",
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => &element.name,
                    _ => "p",
                };
                wanted.push((name, tag.to_owned(), class.to_owned(), is_character));
            }
        } else if let Some(name) = style_of_tag(element) {
            if names.insert(name.clone()) {
                let tag = match &*element.name {
                    "div" | "p" => format!("h{}", name.as_bytes()[name.len() - 1] - b'0'),
                    tag => tag.to_owned(),
                };
                wanted.push((name, tag, String::new(), false));
            }
        }
        if wanted.len() > 2000 {
            break;
        }
    }
    if has_links && names.insert("hyperlink".to_owned()) {
        wanted.push((
            "Hyperlink".into(),
            "span".into(),
            "MsoHyperlink".into(),
            true,
        ));
    }
    // The styles that others are based on.
    let by_name = |name: &str| {
        sheet
            .styles
            .iter()
            .find(|(_, style)| style.name.eq_ignore_ascii_case(name))
    };
    let mut index = 0;
    let mut examples = Vec::new();
    let body = tree
        .children(ROOT)
        .find(|node| {
            tree.element(*node)
                .is_some_and(|element| &*element.name == "body")
        })
        .unwrap_or(ROOT);
    while index < wanted.len() {
        let (name, tag, class, is_character) = wanted[index].clone();
        index += 1;
        let known = by_name(&name).map(|(_, style)| style);
        let parent = known
            .and_then(|style| style.parent.as_ref())
            .map(|parent| parent.to_string());
        if let Some((class, parent)) = parent.as_deref().and_then(by_name) {
            if names.insert(parent.name.to_ascii_lowercase()) {
                wanted.push((
                    parent.name.to_string(),
                    if parent.is_character { "span" } else { "p" }.to_owned(),
                    (*class).to_owned(),
                    parent.is_character,
                ));
            }
        }
        let attributes = if class.is_empty() {
            Vec::new()
        } else {
            vec![("class".into(), class.into())]
        };
        let has_look = tag != "p" && tag != "span";
        let node = tree.add(
            Kind::Element(Element {
                name: tag.into(),
                attributes,
            }),
            body,
        );
        examples.push(Example {
            name,
            node,
            is_character,
            parent,
            next: known.and_then(|style| style.next.as_ref().map(|next| next.to_string())),
            has_look,
        });
    }
    examples
}

impl Reader<'_> {
    /// The identifier of a style by its name. It is made when there is none.
    pub(super) fn need_style(&mut self, name: &str) -> Str {
        if let Some(id) = self.styles.get(name) {
            return id.clone();
        }
        let styles = Arc::make_mut(&mut self.document.styles);
        let id = styles.need(name).unwrap_or_else(|| {
            let id = styles.free_id(name);
            let mut style = Style::new(StyleKind::Paragraph, id.clone(), name);
            style.custom = true;
            style.based_on = styles
                .default_style(StyleKind::Paragraph)
                .map(|style| style.id.clone());
            styles.set(style);
            id
        });
        self.styles.insert(name.to_owned(), id.clone());
        id
    }

    /// The style of an element, if it has one for characters or for paragraphs.
    pub(super) fn class_style(&mut self, element: &Element<'_>, character: bool) -> Option<Str> {
        let class = element.attr("class").unwrap_or("");
        let mut found = None;
        if !class.is_empty() {
            if !self.classes.contains_key(class) {
                let style = style_of_class(class, self.sheet);
                self.classes.insert(class.to_owned(), style);
            }
            found = self.classes.get(class).cloned().flatten();
        }
        if found.is_none() && !character {
            found = style_of_tag(element).map(|name| (name, false));
        }
        let (name, is_character) = found?;
        (is_character == character && name != "Normal").then(|| self.need_style(&name))
    }

    /// Makes the styles look as the style sheets say.
    pub(super) fn define_styles(&mut self, examples: &[Example]) {
        {
            let styles = Arc::make_mut(&mut self.document.styles);
            let mut run = (*styles.run_defaults).clone();
            run.set_font("Times New Roman");
            (run.size, run.size_complex) = (Some(24), Some(24));
            styles.run_defaults = Arc::new(run);
            styles.paragraph_defaults = Arc::default();
        }
        let look = self.page_look();
        // First those that others are based on.
        let mut done: FxHashSet<&str> = FxHashSet::default();
        for example in examples {
            let mut chain = vec![example];
            while let Some(parent) = chain[chain.len() - 1].parent.as_deref() {
                let parent = examples.iter().find(|other| other.name == parent);
                match parent.filter(|parent| !chain.iter().any(|known| known.node == parent.node)) {
                    Some(parent) => chain.push(parent),
                    None => break,
                }
            }
            for example in chain.into_iter().rev() {
                if done.insert(&example.name) {
                    self.define_style(example, &look);
                }
            }
        }
    }

    /// How the text of the page looks outside of all paragraphs.
    fn page_look(&self) -> Look {
        let tree = self.tree;
        let mut look = Look::default();
        let body = tree.children(ROOT).find(|node| {
            tree.element(*node)
                .is_some_and(|element| &*element.name == "body")
        });
        for node in std::iter::once(ROOT).chain(body) {
            if let Some(element) = tree.element(node) {
                let (next, _) = self.style(node, element, &look, &element.name);
                look = Look {
                    left: 0.0,
                    right: 0.0,
                    ..next
                };
            }
        }
        look
    }

    fn define_style(&mut self, example: &Example, page: &Look) {
        let tree = self.tree;
        let Some(element) = tree.element(example.node) else {
            return;
        };
        let (look, own) = self.style(example.node, element, page, &element.name);
        let has_rules = !self
            .sheet
            .index
            .rules_for(&self.sheet.rules, tree, example.node)
            .is_empty();
        let is_normal = example.name == "Normal";
        if !has_rules && !example.has_look && !is_normal {
            return;
        }
        let id = if is_normal {
            let styles = &self.document.styles;
            styles
                .default_style(StyleKind::Paragraph)
                .map_or_else(|| "Normal".into(), |style| style.id.clone())
        } else {
            self.need_style(&example.name)
        };
        let base = example
            .parent
            .as_deref()
            .filter(|parent| *parent != example.name)
            .map(|parent| self.need_style(parent));
        let next = example.next.as_deref().map(|next| self.need_style(next));
        let Some(mut style) = self.document.styles.get(&id).map(|style| (**style).clone()) else {
            return;
        };
        if example.is_character {
            style.kind = StyleKind::Character;
            if style.custom {
                style.based_on = None;
            }
            style.props.run = Arc::new(difference(&look.run, &page.run));
            Arc::make_mut(&mut self.document.styles).set(style);
            return;
        }
        let mut boxed = look.clone();
        self.set_box(&mut boxed, &own, page);
        let level = Level {
            block: Rc::new(self.plain_block(example.node)),
            look: Rc::new(boxed.clone()),
            wrap: None,
            list: None,
            bookmark: None,
            in_cells: false,
            end: super::End::Block,
        };
        let block = self.block(example.node, element, &level.look, &own, None);
        let mut paragraph = (*block.props).clone();
        paragraph.style = None;
        if let Some(base) = base
            .or_else(|| style.based_on.clone())
            .filter(|base| *base != id)
        {
            style.based_on = Some(base);
        }
        if let Some(next) = next {
            style.next = Some(next);
        }
        // The style must not count for itself.
        let mut styles: Styles = (*self.document.styles).clone();
        if let Some(known) = styles.get(&id).map(|known| (**known).clone()) {
            styles.set(Style {
                props: Default::default(),
                ..known
            });
        }
        let beside = Beside::new(&self.document, styles);
        let (mut paragraph, run) =
            beside_style(&beside, style.based_on.as_ref(), &paragraph, &boxed.run);
        if let Some(level) = style.heading_level() {
            paragraph.outline_level = Some(level - 1);
        } else if example.name == "List Paragraph" && !has_rules {
            paragraph.contextual_spacing = Some(true);
        }
        style.props.paragraph = Arc::new(paragraph);
        style.props.run = Arc::new(run);
        Arc::make_mut(&mut self.document.styles).set(style);
    }
}

/// The properties that are not the same below.
fn difference(own: &RunProps, below: &RunProps) -> RunProps {
    own.without(below)
}
