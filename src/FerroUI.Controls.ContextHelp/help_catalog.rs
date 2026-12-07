//! The help catalog: topics, their anchors, search and validation. Plain data, independent of the
//! controls of the crate; a host builds it in code or loads it (it is `serde` data).

use ferroui_base::Visual;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

const MAX_TOPICS: usize = 4096;
const MAX_CATALOG_TEXT_BYTES: usize = 8 * 1024 * 1024;
const MAX_QUERY_CHARS: usize = 256;
const MAX_QUERY_TERMS: usize = 16;

/// A section of a topic: a heading and its paragraphs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HelpSection {
    pub heading: String,
    pub paragraphs: Vec<String>,
}

impl HelpSection {
    pub fn new(heading: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            heading: heading.into(),
            paragraphs: vec![text.into()],
        }
    }

    pub fn paragraph(mut self, text: impl Into<String>) -> Self {
        self.paragraphs.push(text.into());
        self
    }
}

/// A keyboard shortcut of a topic: the keys as the user reads them and what they do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HelpShortcut {
    pub keys: String,
    pub description: String,
}

/// The help of one feature: its title, a summary, sections, shortcuts, the topics related to it,
/// and the controls it explains (its anchors, by name).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HelpTopic {
    pub id: String,
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub category: String,
    /// Ordered native control names. The first is the preferred spotlight anchor.
    #[serde(default)]
    pub anchors: Vec<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub sections: Vec<HelpSection>,
    #[serde(default)]
    pub shortcuts: Vec<HelpShortcut>,
    #[serde(default)]
    pub related: Vec<String>,
}

impl HelpTopic {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        summary: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            summary: summary.into(),
            category: String::new(),
            anchors: Vec::new(),
            keywords: Vec::new(),
            sections: Vec::new(),
            shortcuts: Vec::new(),
            related: Vec::new(),
        }
    }

    pub fn category(mut self, category: impl Into<String>) -> Self {
        self.category = category.into();
        self
    }

    pub fn anchor(mut self, anchor: impl Into<String>) -> Self {
        self.anchors.push(anchor.into());
        self
    }

    pub fn keywords<I, S>(mut self, keywords: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.keywords.extend(keywords.into_iter().map(Into::into));
        self
    }

    pub fn section(mut self, heading: impl Into<String>, text: impl Into<String>) -> Self {
        self.sections.push(HelpSection::new(heading, text));
        self
    }

    pub fn shortcut(mut self, keys: impl Into<String>, description: impl Into<String>) -> Self {
        self.shortcuts.push(HelpShortcut {
            keys: keys.into(),
            description: description.into(),
        });
        self
    }

    pub fn related(mut self, id: impl Into<String>) -> Self {
        self.related.push(id.into());
        self
    }

    /// The anchor the spotlight prefers: the first one.
    pub fn primary_anchor(&self) -> Option<&str> {
        self.anchors.first().map(String::as_str)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// Why a [`HelpCatalog`] could not be built.
#[non_exhaustive]
pub enum HelpCatalogError {
    TooManyTopics,
    TextBudgetExceeded,
    InvalidIdentifier {
        topic: String,
        field: &'static str,
    },
    MissingText {
        topic: String,
        field: &'static str,
    },
    DuplicateTopic(String),
    DuplicateAnchor {
        anchor: String,
        first_topic: String,
        second_topic: String,
    },
    UnknownRelatedTopic {
        topic: String,
        related: String,
    },
}

impl fmt::Display for HelpCatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyTopics => write!(f, "A help catalog supports at most {MAX_TOPICS} topics"),
            Self::TextBudgetExceeded => write!(f, "The help catalog exceeds its 8 MiB text budget"),
            Self::InvalidIdentifier { topic, field } => {
                write!(f, "Help topic {topic:?} has an invalid {field}")
            }
            Self::MissingText { topic, field } => write!(f, "Help topic {topic:?} needs {field}"),
            Self::DuplicateTopic(id) => write!(f, "Duplicate help topic {id:?}"),
            Self::DuplicateAnchor {
                anchor,
                first_topic,
                second_topic,
            } => write!(
                f,
                "Help anchor {anchor:?} belongs to both {first_topic:?} and {second_topic:?}"
            ),
            Self::UnknownRelatedTopic { topic, related } => {
                write!(f, "Help topic {topic:?} links to missing topic {related:?}")
            }
        }
    }
}

impl std::error::Error for HelpCatalogError {}

#[derive(Debug, Clone)]
struct SearchDocument {
    title: String,
    keywords: String,
    summary: String,
    body: String,
}

/// A validated set of help topics with the indexes of their identities, anchors and text.
///
/// An anchor belongs to exactly one topic. Construction validates identities, anchor ownership,
/// related links and a bounded total text budget (4,096 topics, 8 MiB of text) before it builds
/// the indexes.
#[derive(Debug, Clone)]
pub struct HelpCatalog {
    topics: Vec<HelpTopic>,
    ids: BTreeMap<String, usize>,
    anchors: BTreeMap<String, usize>,
    search: Vec<SearchDocument>,
}

/// A topic that matches a search, with its score: an exact title ranks above a title that starts
/// with a term, above keywords, the summary and the body.
impl PartialEq for HelpCatalog {
    /// Two catalogs are equal when they have the same topics in the same order (the indexes
    /// follow from the topics).
    fn eq(&self, other: &Self) -> bool {
        self.topics == other.topics
    }
}

impl Eq for HelpCatalog {}

#[derive(Debug, Clone, Copy)]
pub struct HelpSearchResult<'a> {
    pub topic: &'a HelpTopic,
    pub score: u32,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 256 && id.trim() == id && !id.chars().any(char::is_control)
}

impl HelpCatalog {
    /// Validates all identities, anchor ownership and related links before
    /// publishing indexes. Topic order is retained as a deterministic search tie-break.
    pub fn new(topics: Vec<HelpTopic>) -> Result<Self, HelpCatalogError> {
        if topics.len() > MAX_TOPICS {
            return Err(HelpCatalogError::TooManyTopics);
        }
        let mut ids = BTreeMap::new();
        let mut anchors = BTreeMap::<String, usize>::new();
        let mut text_bytes = 0usize;
        for (index, topic) in topics.iter().enumerate() {
            if !valid_id(&topic.id) {
                return Err(HelpCatalogError::InvalidIdentifier {
                    topic: topic.id.clone(),
                    field: "id",
                });
            }
            if ids.insert(topic.id.clone(), index).is_some() {
                return Err(HelpCatalogError::DuplicateTopic(topic.id.clone()));
            }
            for (field, text) in [("title", &topic.title), ("summary", &topic.summary)] {
                if text.trim().is_empty() {
                    return Err(HelpCatalogError::MissingText {
                        topic: topic.id.clone(),
                        field,
                    });
                }
            }
            for anchor in &topic.anchors {
                if !valid_id(anchor) {
                    return Err(HelpCatalogError::InvalidIdentifier {
                        topic: topic.id.clone(),
                        field: "anchor",
                    });
                }
                if let Some(first) = anchors.insert(anchor.clone(), index) {
                    return Err(HelpCatalogError::DuplicateAnchor {
                        anchor: anchor.clone(),
                        first_topic: topics[first].id.clone(),
                        second_topic: topic.id.clone(),
                    });
                }
            }
            let texts =
                std::iter::once(topic.id.as_str())
                    .chain([
                        topic.title.as_str(),
                        topic.summary.as_str(),
                        topic.category.as_str(),
                    ])
                    .chain(topic.anchors.iter().map(String::as_str))
                    .chain(topic.keywords.iter().map(String::as_str))
                    .chain(topic.related.iter().map(String::as_str))
                    .chain(topic.sections.iter().flat_map(|section| {
                        std::iter::once(section.heading.as_str())
                            .chain(section.paragraphs.iter().map(String::as_str))
                    }))
                    .chain(topic.shortcuts.iter().flat_map(|shortcut| {
                        [shortcut.keys.as_str(), shortcut.description.as_str()]
                    }));
            for text in texts {
                text_bytes = text_bytes.saturating_add(text.len());
                if text_bytes > MAX_CATALOG_TEXT_BYTES {
                    return Err(HelpCatalogError::TextBudgetExceeded);
                }
            }
        }
        for topic in &topics {
            for related in &topic.related {
                if !ids.contains_key(related) {
                    return Err(HelpCatalogError::UnknownRelatedTopic {
                        topic: topic.id.clone(),
                        related: related.clone(),
                    });
                }
            }
        }
        let search = topics
            .iter()
            .map(|topic| SearchDocument {
                title: topic.title.to_lowercase(),
                keywords: topic
                    .keywords
                    .iter()
                    .chain(std::iter::once(&topic.category))
                    .map(|text| text.to_lowercase())
                    .collect::<Vec<_>>()
                    .join(" "),
                summary: topic.summary.to_lowercase(),
                body: topic
                    .sections
                    .iter()
                    .flat_map(|section| {
                        std::iter::once(&section.heading).chain(section.paragraphs.iter())
                    })
                    .chain(
                        topic
                            .shortcuts
                            .iter()
                            .flat_map(|shortcut| [&shortcut.keys, &shortcut.description]),
                    )
                    .map(|text| text.to_lowercase())
                    .collect::<Vec<_>>()
                    .join(" "),
            })
            .collect();
        Ok(Self {
            topics,
            ids,
            anchors,
            search,
        })
    }

    /// The topics, in the order they were given.
    pub fn topics(&self) -> &[HelpTopic] {
        &self.topics
    }
    pub fn len(&self) -> usize {
        self.topics.len()
    }
    pub fn is_empty(&self) -> bool {
        self.topics.is_empty()
    }
    /// The topic with the identity `id`.
    pub fn get(&self, id: &str) -> Option<&HelpTopic> {
        self.ids.get(id).map(|&index| &self.topics[index])
    }
    /// The topic that owns the anchor `anchor`.
    pub fn for_anchor(&self, anchor: &str) -> Option<&HelpTopic> {
        self.anchors.get(anchor).map(|&index| &self.topics[index])
    }

    /// The topic of the first of `anchors` that the catalog knows. Pass the focused or pointed
    /// control name first, then its ancestors. Exact
    /// matches avoid accidental collisions between dynamic control-name prefixes.
    pub fn resolve_anchor_path<'a, 'b>(
        &'a self,
        anchors: impl IntoIterator<Item = &'b str>,
    ) -> Option<&'a HelpTopic> {
        anchors
            .into_iter()
            .find_map(|anchor| self.for_anchor(anchor))
    }

    /// The topic of the nearest of `control` and its visual ancestors whose name is an anchor of
    /// the catalog: what inspecting a control explains.
    pub fn topic_for_control(&self, control: &Visual) -> Option<&HelpTopic> {
        let mut names = Vec::new();
        names.extend(control.name());
        let mut parent = control.get_visual_parent();
        while let Some(visual) = parent {
            names.extend(visual.name());
            parent = visual.get_visual_parent();
        }
        self.resolve_anchor_path(names.iter().map(String::as_str))
    }

    /// Searches the topics: every term of `query` must match. At most `limit` results, the best
    /// first; equal scores keep the order of the catalog.
    pub fn search(&self, query: &str, limit: usize) -> Vec<HelpSearchResult<'_>> {
        self.search_in(query, None, limit)
    }

    /// Searches the topics of one category.
    pub fn search_in(
        &self,
        query: &str,
        category: Option<&str>,
        limit: usize,
    ) -> Vec<HelpSearchResult<'_>> {
        let query = query
            .chars()
            .take(MAX_QUERY_CHARS)
            .collect::<String>()
            .to_lowercase();
        let terms: BTreeSet<_> = query
            .split(|c: char| !c.is_alphanumeric())
            .filter(|term| !term.is_empty())
            .take(MAX_QUERY_TERMS)
            .collect();
        let mut matches = Vec::new();
        for (index, (topic, document)) in self.topics.iter().zip(&self.search).enumerate() {
            if category.is_some_and(|category| topic.category != category) {
                continue;
            }
            let mut score = 0;
            let mut matched = true;
            for term in &terms {
                let part = if document.title == *term {
                    160
                } else if document.title.starts_with(term) {
                    100
                } else if document.title.contains(term) {
                    60
                } else if document.keywords.contains(term) {
                    30
                } else if document.summary.contains(term) {
                    12
                } else if document.body.contains(term) {
                    4
                } else {
                    0
                };
                if part == 0 {
                    matched = false;
                    break;
                }
                score += part;
            }
            if matched {
                if !query.trim().is_empty() && document.title == query.trim() {
                    score += 1000;
                }
                matches.push((index, score));
            }
        }
        matches.sort_by(|(left_index, left_score), (right_index, right_score)| {
            right_score
                .cmp(left_score)
                .then(left_index.cmp(right_index))
        });
        matches
            .into_iter()
            .take(limit.min(MAX_TOPICS))
            .map(|(index, score)| HelpSearchResult {
                topic: &self.topics[index],
                score,
            })
            .collect()
    }
}
