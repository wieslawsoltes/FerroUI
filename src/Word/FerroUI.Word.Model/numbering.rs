use crate::props::*;
use crate::Str;
use ferroui_openxml::Element;
use rustc_hash::FxHashMap;
use std::sync::Arc;

named! {
    /// How many levels the program offers for a list.
    pub enum ListKind {
        SingleLevel = "singleLevel",
        MultiLevel = "multilevel",
        HybridMultiLevel = "hybridMultilevel",
    }
}
named! {
    /// What is between the number and the text.
    pub enum LevelSuffix { Tab = "tab", Space = "space", Nothing = "nothing", }
}

/// A level of a list: how its numbers look and where its paragraphs start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    pub level: u8,
    pub start: i32,
    pub format: NumberFormat,
    /// The pattern of a format the program has no name for, such as `001, 002, 003, ...`.
    pub custom_format: Option<Str>,
    /// The level after which the numbers start again; 0 for never, absent for the one above.
    pub restart: Option<i32>,
    /// The paragraph style that is numbered by this level.
    pub style: Option<Str>,
    /// Numbers of the levels above are shown as decimals.
    pub legal: bool,
    pub suffix: LevelSuffix,
    /// The text of the number: `%1.%2` stands for the numbers of the first two levels.
    pub text: Str,
    /// The picture of a bullet.
    pub picture: Option<i32>,
    pub legacy: Option<Arc<Element>>,
    pub justification: Justification,
    pub paragraph: Arc<ParagraphProps>,
    pub run: Arc<RunProps>,
    /// The program made the level up, nobody has used it.
    pub tentative: bool,
    pub template: Option<Str>,
}

impl Level {
    pub fn new(level: u8, format: NumberFormat, text: impl Into<Str>) -> Self {
        Self {
            level,
            start: 1,
            format,
            custom_format: None,
            restart: None,
            style: None,
            legal: false,
            suffix: LevelSuffix::Tab,
            text: text.into(),
            picture: None,
            legacy: None,
            justification: Justification::Start,
            paragraph: Arc::default(),
            run: Arc::default(),
            tentative: false,
            template: None,
        }
    }
}

/// A definition of a list with up to nine levels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbstractList {
    pub id: i32,
    pub kind: Option<ListKind>,
    pub name: Option<Str>,
    /// The identifiers the program compares lists by when it pastes.
    pub number_id: Option<Str>,
    pub template: Option<Str>,
    /// The numbering style this definition is for.
    pub style_link: Option<Str>,
    /// The numbering style that has the levels.
    pub number_style_link: Option<Str>,
    pub restart_after_break: Option<bool>,
    pub levels: Vec<Level>,
    pub extra: Vec<Arc<Element>>,
}

/// A change a list makes to a level of its definition.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LevelOverride {
    pub level: u8,
    pub start: Option<i32>,
    pub definition: Option<Level>,
}

/// A list paragraphs belong to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List {
    pub id: i32,
    pub definition: i32,
    pub overrides: Vec<LevelOverride>,
}

/// The lists of a document.
#[derive(Clone, Debug, Default)]
pub struct Numbering {
    definitions: Vec<Arc<AbstractList>>,
    lists: Vec<Arc<List>>,
    definition_index: FxHashMap<i32, usize>,
    list_index: FxHashMap<i32, usize>,
    /// The pictures of bullets by their numbers.
    pub pictures: Vec<(i32, Arc<Element>)>,
    pub extra: Vec<Arc<Element>>,
}

impl Numbering {
    pub fn is_empty(&self) -> bool {
        self.lists.is_empty() && self.definitions.is_empty()
    }

    pub fn definitions(&self) -> impl Iterator<Item = &Arc<AbstractList>> {
        self.definitions.iter()
    }

    pub fn lists(&self) -> impl Iterator<Item = &Arc<List>> {
        self.lists.iter()
    }

    pub fn definition(&self, id: i32) -> Option<&Arc<AbstractList>> {
        self.definition_index
            .get(&id)
            .map(|&index| &self.definitions[index])
    }

    pub fn list(&self, id: i32) -> Option<&Arc<List>> {
        self.list_index.get(&id).map(|&index| &self.lists[index])
    }

    pub fn set_definition(&mut self, definition: AbstractList) {
        match self.definition_index.get(&definition.id) {
            Some(&index) => self.definitions[index] = Arc::new(definition),
            None => {
                self.definition_index
                    .insert(definition.id, self.definitions.len());
                self.definitions.push(Arc::new(definition));
            }
        }
    }

    pub fn set_list(&mut self, list: List) {
        match self.list_index.get(&list.id) {
            Some(&index) => self.lists[index] = Arc::new(list),
            None => {
                self.list_index.insert(list.id, self.lists.len());
                self.lists.push(Arc::new(list));
            }
        }
    }

    /// Adds a definition and a list of it, and returns the number of the list.
    pub fn add(&mut self, mut definition: AbstractList) -> i32 {
        definition.id = self
            .definitions
            .iter()
            .map(|other| other.id + 1)
            .max()
            .unwrap_or(0)
            .max(0);
        let id = definition.id;
        self.set_definition(definition);
        self.add_list(id)
    }

    /// Adds a list of a definition that counts on its own.
    pub fn add_list(&mut self, definition: i32) -> i32 {
        let id = self
            .lists
            .iter()
            .map(|other| other.id + 1)
            .max()
            .unwrap_or(1)
            .max(1);
        self.set_list(List {
            id,
            definition,
            overrides: Vec::new(),
        });
        id
    }

    /// The definition that has the levels of a list: one that links to a numbering style takes
    /// those of the definition of that style.
    pub fn definition_of(&self, list: &List, styles: &crate::Styles) -> Option<&Arc<AbstractList>> {
        let definition = self.definition(list.definition)?;
        let Some(link) = definition
            .number_style_link
            .as_deref()
            .filter(|_| definition.levels.is_empty())
        else {
            return Some(definition);
        };
        let linked = || {
            let id = styles.get(link)?.props.paragraph.list?.list?;
            self.definition(self.list(id)?.definition)
        };
        linked()
            .filter(|other| !other.levels.is_empty())
            .or_else(|| {
                self.definitions
                    .iter()
                    .find(|other| other.style_link.as_deref() == Some(link))
            })
            .or(Some(definition))
    }

    /// A level of a list with what the list changes, and the number it starts from.
    pub fn level<'n>(
        &'n self,
        list: i32,
        level: u8,
        styles: &crate::Styles,
    ) -> Option<(&'n Level, i32)> {
        let list = self.list(list)?;
        let change = list.overrides.iter().find(|change| change.level == level);
        let defined = || {
            self.definition_of(list, styles)?
                .levels
                .iter()
                .find(|other| other.level == level)
        };
        let found = change
            .and_then(|change| change.definition.as_ref())
            .or_else(defined)?;
        Some((
            found,
            change
                .and_then(|change| change.start)
                .unwrap_or(found.start),
        ))
    }
}
