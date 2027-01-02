use crate::props::*;
use crate::Str;
use ferroui_openxml::Element;
use rustc_hash::FxHashMap;
use std::sync::Arc;

named! {
    pub enum StyleKind {
        Paragraph = "paragraph",
        Character = "character",
        Table = "table",
        Numbering = "numbering",
    }
}

/// The properties of a part of a table style.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StylePart {
    pub paragraph: Arc<ParagraphProps>,
    pub run: Arc<RunProps>,
    pub table: Arc<TableProps>,
    pub row: Arc<RowProps>,
    pub cell: Arc<CellProps>,
}

impl StylePart {
    /// Lays the properties of another part over these.
    pub fn apply_over(&mut self, over: &Self) {
        Arc::make_mut(&mut self.paragraph).apply_over(&over.paragraph);
        Arc::make_mut(&mut self.run).apply(&over.run);
        Arc::make_mut(&mut self.table).apply_over(&over.table);
        Arc::make_mut(&mut self.row).apply(&over.row);
        Arc::make_mut(&mut self.cell).apply_over(&over.cell);
    }
}

/// A named set of properties.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Style {
    pub kind: StyleKind,
    pub id: Str,
    /// The name in English for the styles every document has, whatever the language of the
    /// program.
    pub name: Str,
    pub aliases: Option<Str>,
    pub based_on: Option<Str>,
    /// The style of the paragraph that follows one of this style.
    pub next: Option<Str>,
    /// The character style of a paragraph style, and the other way round.
    pub link: Option<Str>,
    /// The style of its kind for text that names none.
    pub default: bool,
    /// Not one of the styles of the program.
    pub custom: bool,
    /// The place in the list of styles.
    pub priority: Option<i32>,
    pub hidden: bool,
    pub semi_hidden: bool,
    pub unhide_when_used: bool,
    /// Shown in the gallery.
    pub quick: bool,
    pub locked: bool,
    /// The style changes when text of it is formatted.
    pub auto_redefine: bool,
    pub props: StylePart,
    /// The parts of a table style with formatting of their own.
    pub parts: Vec<(TablePart, StylePart)>,
    pub extra: Vec<Arc<Element>>,
}

impl Style {
    pub fn new(kind: StyleKind, id: impl Into<Str>, name: impl Into<Str>) -> Self {
        Self {
            kind,
            id: id.into(),
            name: name.into(),
            aliases: None,
            based_on: None,
            next: None,
            link: None,
            default: false,
            custom: false,
            priority: None,
            hidden: false,
            semi_hidden: false,
            unhide_when_used: false,
            quick: false,
            locked: false,
            auto_redefine: false,
            props: StylePart::default(),
            parts: Vec::new(),
            extra: Vec::new(),
        }
    }

    pub fn part(&self, part: TablePart) -> Option<&StylePart> {
        self.parts
            .iter()
            .find(|(other, _)| *other == part)
            .map(|(_, props)| props)
    }

    /// The part of a table style to change, which is added when the style does not have it. The
    /// whole table is what the style itself states.
    pub fn part_mut(&mut self, part: TablePart) -> &mut StylePart {
        if part == TablePart::WholeTable {
            return &mut self.props;
        }
        let known = self.parts.iter().position(|(other, _)| *other == part);
        let index = known.unwrap_or_else(|| {
            self.parts.push((part, StylePart::default()));
            self.parts.len() - 1
        });
        &mut self.parts[index].1
    }

    /// The level of the heading a built-in style is for, from 1.
    pub fn heading_level(&self) -> Option<u8> {
        let level = self
            .name
            .to_ascii_lowercase()
            .strip_prefix("heading ")?
            .parse()
            .ok()?;
        (1..=9).contains(&level).then_some(level)
    }
}

/// The styles of a document and the properties all text starts from.
#[derive(Clone, Debug, Default)]
pub struct Styles {
    pub run_defaults: Arc<RunProps>,
    pub paragraph_defaults: Arc<ParagraphProps>,
    /// Which styles of the program are hidden or offered before they are used.
    pub latent: Option<Arc<Element>>,
    items: Vec<Arc<Style>>,
    index: FxHashMap<Str, usize>,
}

impl Styles {
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Arc<Style>> + ExactSizeIterator {
        self.items.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<&Arc<Style>> {
        self.index.get(id).map(|&index| &self.items[index])
    }

    /// A style by the name people see.
    pub fn by_name(&self, name: &str) -> Option<&Arc<Style>> {
        self.items.iter().find(|style| {
            style.name.eq_ignore_ascii_case(name)
                || style.aliases.as_deref().is_some_and(|aliases| {
                    aliases.split([',', ';']).any(|alias| alias.trim() == name)
                })
        })
    }

    /// What a part of a table has from a table style and from those that it is based on.
    pub fn table_part(&self, id: &str, part: TablePart) -> StylePart {
        let mut chain: Vec<&Arc<Style>> = Vec::new();
        let mut next = self.get(id);
        while let Some(style) = next {
            if chain.iter().any(|known| known.id == style.id) {
                break;
            }
            chain.push(style);
            next = style.based_on.as_deref().and_then(|base| self.get(base));
        }
        let mut all = StylePart::default();
        for style in chain.into_iter().rev() {
            let own = (part == TablePart::WholeTable).then_some(&style.props);
            for over in own.into_iter().chain(style.part(part)) {
                all.apply_over(over);
            }
        }
        all
    }

    /// Adds a style, or replaces the one of the same identifier.
    pub fn set(&mut self, style: Style) {
        match self.index.get(&style.id) {
            Some(&index) => self.items[index] = Arc::new(style),
            None => {
                self.index.insert(style.id.clone(), self.items.len());
                self.items.push(Arc::new(style));
            }
        }
    }

    pub fn remove(&mut self, id: &str) -> Option<Arc<Style>> {
        let index = self.index.remove(id)?;
        let style = self.items.remove(index);
        for other in self.index.values_mut() {
            if *other > index {
                *other -= 1;
            }
        }
        Some(style)
    }

    /// The style of text that names none.
    pub fn default_style(&self, kind: StyleKind) -> Option<&Arc<Style>> {
        self.items
            .iter()
            .find(|style| style.default && style.kind == kind)
    }

    /// The styles a style is based on, from itself to the root.
    pub fn chain(&self, id: &str) -> Vec<&Arc<Style>> {
        let mut chain: Vec<&Arc<Style>> = Vec::new();
        let mut next = self.get(id);
        while let Some(style) = next {
            // A file can make a style depend on itself.
            if chain.iter().any(|known| known.id == style.id) {
                break;
            }
            chain.push(style);
            next = style
                .based_on
                .as_deref()
                .and_then(|id| self.get(id))
                .filter(|base| base.kind == style.kind);
        }
        chain
    }

    /// An identifier no style has, made from a name.
    pub fn free_id(&self, name: &str) -> Str {
        let stem: String = name.chars().filter(|char| char.is_alphanumeric()).collect();
        let stem = if stem.is_empty() {
            "Style".to_owned()
        } else {
            stem
        };
        std::iter::once(stem.clone())
            .chain((1..).map(|number| format!("{stem}{number}")))
            .find(|id| !self.index.contains_key(id.as_str()))
            .unwrap_or_default()
            .into()
    }
}
