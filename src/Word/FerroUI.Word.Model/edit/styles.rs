//! The styles of the document.

use super::{Action, Editor};
use crate::props::*;
use crate::{AbstractList, ListRef, NumberFormat, Str, Style, StyleKind};
use std::sync::Arc;

impl Editor {
    /// The identifier of a style by its name; a style of the program is added when the document
    /// does not have it.
    pub(crate) fn need_style(&mut self, name: &str) -> Option<Str> {
        if let Some(style) = self.document.styles.by_name(name) {
            return Some(style.id.clone());
        }
        crate::builtin_style(name)?;
        let id = Arc::make_mut(&mut self.document.styles).need(name)?;
        // The two styles for lists have a list of their own, which counts through the document.
        let list = match name {
            "List Bullet" => AbstractList::usual_bullets(),
            "List Number" => AbstractList::numbers(NumberFormat::Decimal, "%1."),
            _ => return Some(id),
        };
        let list = Arc::make_mut(&mut self.document.numbering).add(list);
        let styles = Arc::make_mut(&mut self.document.styles);
        let mut style = (**styles.get(&id)?).clone();
        Arc::make_mut(&mut style.props.paragraph).list = Some(ListRef {
            list: Some(list),
            level: Some(0),
        });
        styles.set(style);
        Some(id)
    }

    /// Gives the selection a style by its name, which can be one of the program that the document
    /// does not have yet.
    pub fn set_style_by_name(&mut self, name: &str) -> bool {
        if self.document.styles.by_name(name).is_none() && crate::builtin_style(name).is_none() {
            return false;
        }
        self.change(Action::Style, |editor| {
            editor
                .need_style(name)
                .is_some_and(|id| editor.set_style(&id))
        })
    }

    /// Adds a style or replaces the one of the same identifier. The character style of a
    /// paragraph style gets its characters.
    pub fn put_style(&mut self, style: Style) -> bool {
        if self.read_only {
            return false;
        }
        self.change(Action::Style, |editor| {
            let styles = Arc::make_mut(&mut editor.document.styles);
            let twin = style.link.as_deref().and_then(|link| styles.get(link));
            let is_pair = |twin: &&Arc<Style>| {
                (style.kind, twin.kind) == (StyleKind::Paragraph, StyleKind::Character)
            };
            if let Some(twin) = twin.filter(is_pair) {
                let mut twin = (**twin).clone();
                twin.props.run = Arc::clone(&style.props.run);
                styles.set(twin);
            }
            styles.set(style);
        });
        true
    }

    /// Gives a paragraph style a character style of its own, so that it can also be given to a
    /// part of a paragraph.
    pub fn link_style(&mut self, id: &str) -> bool {
        let Some(style) = self.document.styles.get(id).cloned() else {
            return false;
        };
        if self.read_only || style.kind != StyleKind::Paragraph || style.link.is_some() {
            return false;
        }
        self.change(Action::Style, |editor| {
            let styles = Arc::make_mut(&mut editor.document.styles);
            let name = format!("{} Char", style.name);
            let mut twin = Style::new(StyleKind::Character, styles.free_id(&name), name);
            twin.custom = true;
            twin.link = Some(style.id.clone());
            let usual = styles.default_style(StyleKind::Character);
            twin.based_on = usual.map(|usual| usual.id.clone());
            twin.props.run = Arc::clone(&style.props.run);
            let mut style = (*style).clone();
            style.link = Some(twin.id.clone());
            styles.set(twin);
            styles.set(style);
        });
        true
    }

    /// Makes a style of the formatting at the caret and gives it to the selected paragraphs.
    pub fn new_style(&mut self, name: &str) -> Option<Str> {
        if name.trim().is_empty() || self.document.styles.by_name(name).is_some() {
            return None;
        }
        let position = self.selection.focus.clone();
        let paragraph = self.paragraph_at(&position)?.clone();
        let run = self.typing_props();
        let id = self.document.styles.free_id(name);
        let mut style = Style::new(StyleKind::Paragraph, id.clone(), name);
        style.custom = true;
        style.quick = true;
        style.based_on = paragraph.props.style.clone().or_else(|| {
            self.document
                .styles
                .default_style(StyleKind::Paragraph)
                .map(|style| style.id.clone())
        });
        let mut props = (*paragraph.props).clone();
        props.style = None;
        props.change = None;
        props.frame = None;
        style.props.paragraph = Arc::new(props);
        let mut run = (*run).clone();
        run.style = None;
        run.change = None;
        style.props.run = Arc::new(run);
        self.change(Action::Style, |editor| {
            Arc::make_mut(&mut editor.document.styles).set(style);
            editor.set_style(&id);
        });
        Some(id)
    }

    /// Lets a style have the formatting of the selected text.
    pub fn update_style(&mut self, id: &str) -> bool {
        let Some(mut style) = self.document.styles.get(id).map(|style| (**style).clone()) else {
            return false;
        };
        let position = self.selection.range().start;
        let Some(paragraph) = self.paragraph_at(&position).cloned() else {
            return false;
        };
        let typing = self.typing_props();
        self.change(Action::Style, |editor| {
            let mut run = (*typing).clone();
            run.style = None;
            run.change = None;
            let mut own = (*paragraph.props).clone();
            own.style = None;
            own.change = None;
            own.frame = None;
            Arc::make_mut(&mut style.props.run).apply(&run);
            if style.kind == StyleKind::Paragraph {
                Arc::make_mut(&mut style.props.paragraph).apply_over(&own);
            }
            let kind = style.kind;
            Arc::make_mut(&mut editor.document.styles).set(style);
            // The formatting is that of the style now.
            if kind == StyleKind::Paragraph {
                editor.change_paragraphs(Action::Style, &mut |props, _| props.clear(&own));
                let paths = editor.selected_paragraphs();
                for path in paths {
                    let length = editor
                        .story()
                        .paragraph(&path)
                        .map_or(0, crate::Paragraph::len);
                    let range = crate::TextRange {
                        start: crate::Position::new(position.story, path.clone(), 0),
                        end: crate::Position::new(position.story, path, length),
                    };
                    editor.change_text(
                        &range,
                        &mut |props, _| {
                            let same = props.common(&run);
                            props.clear(&same);
                        },
                        true,
                    );
                }
            }
        });
        true
    }

    /// Deletes a style. What had it gets the one it is based on.
    pub fn delete_style(&mut self, id: &str) -> bool {
        let Some(style) = self.document.styles.get(id).cloned() else {
            return false;
        };
        if style.default || self.read_only {
            return false;
        }
        let base = style
            .based_on
            .as_deref()
            .and_then(|id| self.document.styles.get(id))
            .filter(|base| !base.default && base.kind == style.kind)
            .map(|base| base.id.clone());
        self.change(Action::Style, |editor| {
            editor.replace_style(&style, base.as_ref());
            let styles = Arc::make_mut(&mut editor.document.styles);
            styles.remove(&style.id);
            let others: Vec<Style> = styles
                .iter()
                .filter(|other| {
                    [&other.based_on, &other.next, &other.link]
                        .into_iter()
                        .any(|link| link.as_ref() == Some(&style.id))
                })
                .map(|other| (**other).clone())
                .collect();
            for mut other in others {
                for (link, with) in [
                    (&mut other.based_on, style.based_on.clone()),
                    (&mut other.next, None),
                    (&mut other.link, None),
                ] {
                    if link.as_ref() == Some(&style.id) {
                        *link = with;
                    }
                }
                styles.set(other);
            }
        });
        true
    }

    /// Gives everything that has a style another one.
    fn replace_style(&mut self, style: &Style, with: Option<&Str>) {
        let stories: Vec<_> = self
            .document
            .stories()
            .map(|(id, story)| (id, story.clone()))
            .collect();
        for (id, story) in stories {
            let mut next = Some(story.first());
            while let Some(path) = next {
                next = story.next(&path);
                let Some(paragraph) = story.paragraph(&path) else {
                    continue;
                };
                let uses = match style.kind {
                    StyleKind::Paragraph => paragraph.props.style.as_ref() == Some(&style.id),
                    StyleKind::Character => paragraph
                        .runs
                        .iter()
                        .map(|run| &run.props)
                        .chain([&paragraph.mark])
                        .any(|props| props.style.as_ref() == Some(&style.id)),
                    _ => false,
                };
                if !uses {
                    continue;
                }
                let change = |props: &mut Arc<RunProps>| {
                    if props.style.as_ref() == Some(&style.id) {
                        Arc::make_mut(props).style = with.cloned();
                    }
                };
                self.update_paragraph(id, &path, |paragraph| {
                    if style.kind == StyleKind::Paragraph {
                        Arc::make_mut(&mut paragraph.props).style = with.cloned();
                    } else {
                        for run in &mut paragraph.runs {
                            change(&mut run.props);
                        }
                        change(&mut paragraph.mark);
                        paragraph.normalize();
                    }
                });
            }
        }
    }
}
