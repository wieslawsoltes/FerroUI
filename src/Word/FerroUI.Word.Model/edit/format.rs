//! The formatting of text and paragraphs.

use super::shape_text::Looks;
use super::{Action, Editor};
use crate::content::*;
use crate::props::*;
use crate::resolve::{ParagraphFormat, Resolver};
use crate::{Path, Position, Str, Style, StyleKind, TextRange};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// A property of text that a command turns on and off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Toggle {
    Bold,
    Italic,
    Underline(UnderlineKind),
    Strike,
    DoubleStrike,
    Superscript,
    Subscript,
    SmallCaps,
    Caps,
    Hidden,
    Outline,
    Shadow,
    Emboss,
    Imprint,
}

/// The formatting of the selected text. A property is absent where the text differs in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Format {
    /// The effective properties of the characters.
    pub run: RunProps,
    /// The name of the font of letters.
    pub font: Option<Str>,
    /// The font of East Asian characters.
    pub font_east_asia: Option<Str>,
    /// The effective properties of the paragraphs.
    pub paragraph: ParagraphProps,
    /// The identifier of the style of the paragraphs.
    pub paragraph_style: Option<Str>,
    /// The identifier of the character style; the inner one is absent for text without one.
    pub character_style: Option<Option<Str>>,
    /// The list and the level of the paragraphs; the inner one is absent outside of lists.
    pub list: Option<Option<(i32, u8)>>,
}

impl Toggle {
    /// The properties of text that has it, or that has it no more.
    pub fn props(self, on: bool) -> RunProps {
        let mut over = RunProps::default();
        match self {
            Toggle::Bold => {
                over.bold = Some(on);
                over.bold_complex = Some(on);
            }
            Toggle::Italic => {
                over.italic = Some(on);
                over.italic_complex = Some(on);
            }
            Toggle::Underline(kind) => {
                over.underline = Some(Underline {
                    kind: if on { kind } else { UnderlineKind::None },
                    color: None,
                });
            }
            Toggle::Strike => {
                over.strike = Some(on);
                over.double_strike = on.then_some(false);
            }
            Toggle::DoubleStrike => {
                over.double_strike = Some(on);
                over.strike = on.then_some(false);
            }
            Toggle::Superscript | Toggle::Subscript => {
                over.vertical = Some(match self {
                    _ if !on => VerticalPosition::Baseline,
                    Toggle::Superscript => VerticalPosition::Superscript,
                    _ => VerticalPosition::Subscript,
                });
            }
            Toggle::SmallCaps => {
                over.small_caps = Some(on);
                over.caps = on.then_some(false);
            }
            Toggle::Caps => {
                over.caps = Some(on);
                over.small_caps = on.then_some(false);
            }
            Toggle::Hidden => over.vanish = Some(on),
            Toggle::Outline => over.outline = Some(on),
            Toggle::Shadow => over.shadow = Some(on),
            Toggle::Emboss => {
                over.emboss = Some(on);
                over.imprint = on.then_some(false);
            }
            Toggle::Imprint => {
                over.imprint = Some(on);
                over.emboss = on.then_some(false);
            }
        }
        over
    }
}

impl Format {
    /// Whether all of the selected text has a property.
    pub fn has(&self, toggle: Toggle) -> bool {
        let run = &self.run;
        let on = |value: Option<bool>| value == Some(true);
        match toggle {
            Toggle::Bold => on(run.bold),
            Toggle::Italic => on(run.italic),
            Toggle::Underline(kind) => run.underline.is_some_and(|line| {
                line.kind == kind
                    || (kind == UnderlineKind::Single && line.kind != UnderlineKind::None)
            }),
            Toggle::Strike => on(run.strike),
            Toggle::DoubleStrike => on(run.double_strike),
            Toggle::Superscript => run.vertical == Some(VerticalPosition::Superscript),
            Toggle::Subscript => run.vertical == Some(VerticalPosition::Subscript),
            Toggle::SmallCaps => on(run.small_caps),
            Toggle::Caps => on(run.caps),
            Toggle::Hidden => on(run.vanish),
            Toggle::Outline => on(run.outline),
            Toggle::Shadow => on(run.shadow),
            Toggle::Emboss => on(run.emboss),
            Toggle::Imprint => on(run.imprint),
        }
    }
}

impl RunProps {
    /// The values of text that no style changes.
    pub fn usual() -> Self {
        Self {
            bold: Some(false),
            bold_complex: Some(false),
            italic: Some(false),
            italic_complex: Some(false),
            caps: Some(false),
            small_caps: Some(false),
            strike: Some(false),
            double_strike: Some(false),
            outline: Some(false),
            shadow: Some(false),
            emboss: Some(false),
            imprint: Some(false),
            no_proof: Some(false),
            vanish: Some(false),
            color: Some(Color::Auto),
            spacing: Some(0),
            scale: Some(100),
            kern: Some(0),
            position: Some(0),
            size: Some(20),
            size_complex: Some(20),
            highlight: Some(Highlight::None),
            underline: Some(Underline {
                kind: UnderlineKind::None,
                color: None,
            }),
            border: Some(Border::NONE),
            vertical: Some(VerticalPosition::Baseline),
            right_to_left: Some(false),
            emphasis: Some(Emphasis::None),
            ligatures: Some(Ligatures::None),
            number_form: Some(NumberForm::Default),
            number_spacing: Some(NumberSpacing::Default),
            contextual_alternates: Some(false),
            ..Self::default()
        }
    }

    /// The same size for all characters, in half-points.
    pub fn set_size(&mut self, size: i32) {
        self.size = Some(size);
        self.size_complex = Some(size);
    }

    /// Lays `over` on these properties and leaves out what `base`, the properties of the styles,
    /// says too.
    pub(crate) fn change_over(&mut self, over: &Self, base: &Self) {
        let mut usual = Self::usual();
        usual.apply(base);
        self.clear(over);
        self.apply(&over.without(&usual));
    }
}

impl ParagraphProps {
    /// The values of a paragraph that no style changes.
    pub fn usual() -> Self {
        Self {
            keep_next: Some(false),
            keep_lines: Some(false),
            page_break_before: Some(false),
            widow_control: Some(true),
            suppress_line_numbers: Some(false),
            suppress_hyphens: Some(false),
            right_to_left: Some(false),
            before: Some(0),
            before_auto: Some(false),
            after: Some(0),
            after_auto: Some(false),
            line: Some(240),
            line_rule: Some(LineRule::Auto),
            indent_start: Some(0),
            indent_end: Some(0),
            first_line: Some(0),
            contextual_spacing: Some(false),
            mirror_indents: Some(false),
            justification: Some(Justification::Start),
            outline_level: Some(9),
            snap_to_grid: Some(true),
            ..Self::default()
        }
    }

    pub(crate) fn change_over(&mut self, over: &Self, base: &Self) {
        let mut usual = Self::usual();
        usual.apply(base);
        self.clear(over);
        self.apply(&over.without(&usual));
        // A distance in other units or an automatic one would win over the one that is set.
        if over.before.is_some() && over.before_auto.is_none() {
            self.before_auto = usual.before_auto.filter(|on| *on).map(|_| false);
            self.before_lines = usual.before_lines.map(|_| 0);
        }
        if over.after.is_some() && over.after_auto.is_none() {
            self.after_auto = usual.after_auto.filter(|on| *on).map(|_| false);
            self.after_lines = usual.after_lines.map(|_| 0);
        }
        if over.indent_start.is_some() {
            self.indent_start_chars = usual.indent_start_chars.map(|_| 0);
        }
        if over.indent_end.is_some() {
            self.indent_end_chars = usual.indent_end_chars.map(|_| 0);
        }
        if over.first_line.is_some() {
            self.first_line_chars = usual.first_line_chars.map(|_| 0);
        }
    }
}

/// Changes the properties of runs and keeps equal ones shared.
#[derive(Default)]
struct Changed {
    known: FxHashMap<(usize, usize), (Arc<RunProps>, Arc<RunProps>)>,
}

impl Changed {
    fn apply(
        &mut self,
        props: &mut Arc<RunProps>,
        format: &Arc<ParagraphFormat>,
        change: &mut dyn FnMut(&mut RunProps),
    ) {
        let key = (Arc::as_ptr(props) as usize, Arc::as_ptr(format) as usize);
        let (_, new) = self.known.entry(key).or_insert_with(|| {
            let mut new = (**props).clone();
            change(&mut new);
            let new = if new == **props {
                props.clone()
            } else {
                Arc::new(new)
            };
            (props.clone(), new)
        });
        *props = new.clone();
    }
}

/// Notes on changed properties what they were before, for a revision.
macro_rules! note_change {
    ($props:expr, $old:expr, $author:expr) => {{
        let mut old = $old;
        let known = old.change.take();
        let mut plain = $props.clone();
        plain.change = None;
        let change = match known {
            Some(change) => change,
            None => Arc::new(PropertyChange {
                author: $author.clone(),
                old: Arc::new(old),
            }),
        };
        $props.change = (*change.old != plain).then_some(change);
    }};
}
pub(crate) use note_change;

fn ruby_of(run: &Run) -> Option<&Ruby> {
    match &**run.content.object()? {
        Object::Ruby(ruby) => Some(ruby),
        _ => None,
    }
}

fn equation_of(run: &Run) -> Option<&Equation> {
    match &run.content {
        Content::Object(object) => match &**object {
            Object::Equation(equation) => Some(equation),
            _ => None,
        },
        _ => None,
    }
}

/// What changes the properties of text: it gets those of the run, and what the run would have
/// without any of its own but its style.
type RunChange<'c> = &'c mut dyn FnMut(&mut RunProps, &RunProps);

impl Editor {
    /// The ranges a command for the selection changes, and whether the marks at the ends of
    /// their paragraphs belong to them.
    fn format_ranges(&self) -> (Vec<TextRange>, bool) {
        let ranges = self.selection.ranges(&self.document);
        let story = self.selection.focus.story;
        let whole = self.selection.cell_range(&self.document).is_some()
            || (self.selection.range()
                == TextRange {
                    start: self.document.start_of(story),
                    end: self.document.end_of(story),
                });
        (ranges, whole)
    }

    /// Gives the selected text properties. Without a selection the text typed next gets them.
    pub fn format_text(&mut self, over: &RunProps) -> bool {
        self.change_runs(&mut |props, base| props.change_over(over, base))
    }

    /// Replaces the effects of the selected text that have some names: `glow`, `shadow`,
    /// `reflection`, `textOutline` and `textFill`. The new ones are elements of DrawingML with
    /// these names.
    pub fn set_text_effects(&mut self, names: &[&str], new: &[ferroui_openxml::Element]) -> bool {
        self.change_runs(&mut |props, base| {
            if props.effects.is_none() {
                props.effects.clone_from(&base.effects);
            }
            props.set_effects(names, new);
            if props.effects.as_ref().is_some_and(Vec::is_empty) && base.effects.is_none() {
                props.effects = None;
            }
        })
    }

    /// Turns a property of the selected text on, or off where all of it has it.
    pub fn toggle(&mut self, toggle: Toggle) -> bool {
        let on = !self.has(toggle);
        self.format_text(&toggle.props(on))
    }

    /// Whether all of the selected text has a property.
    pub fn has(&mut self, toggle: Toggle) -> bool {
        self.format().has(toggle)
    }

    /// Makes the selected text larger or smaller: to the next of the usual sizes, or by half a
    /// point for `fine`.
    pub fn grow_text(&mut self, larger: bool, fine: bool) -> bool {
        self.change_runs(&mut |props, base| {
            let size = props.size.or(base.size).unwrap_or(20);
            let mut over = RunProps::default();
            over.set_size(next_size(size, larger, fine));
            props.change_over(&over, base);
        })
    }

    /// Takes the direct formatting and the character styles off the selected text.
    pub fn clear_text_format(&mut self) -> bool {
        self.change_runs(&mut |props, _| {
            *props = RunProps {
                language: props.language.take(),
                language_east_asia: props.language_east_asia.take(),
                language_complex: props.language_complex.take(),
                right_to_left: props.right_to_left,
                change: props.change.take(),
                ..RunProps::default()
            };
        })
    }

    /// Takes all formatting away: direct one, styles and lists.
    pub fn clear_format(&mut self) -> bool {
        self.change(Action::Format, |editor| {
            let text = editor.clear_text_format();
            let paragraphs = editor.change_paragraphs(Action::Format, &mut |props, _| {
                *props = ParagraphProps {
                    change: props.change.take(),
                    frame: props.frame.take(),
                    ..ParagraphProps::default()
                };
            });
            text || paragraphs
        })
    }

    fn change_runs(&mut self, change: RunChange) -> bool {
        let in_shapes = self.in_shapes(Looks::Characters, Action::Format, &mut |editor| {
            editor.change_runs(change)
        });
        if let Some(is_done) = in_shapes {
            return is_done;
        }
        if self.selection.is_caret() {
            let position = self.selection.focus.clone();
            if !self.can_format(&TextRange::at(position.clone())) {
                return false;
            }
            let mut props = (*self.typing_props()).clone();
            let base = self.base_of(&position, &props);
            change(&mut props, &base);
            let empty = self
                .paragraph_at(&position)
                .is_some_and(Paragraph::is_empty);
            if empty {
                // The mark of an empty paragraph shows the format.
                self.change(Action::Format, |editor| {
                    let range = TextRange::at(position.clone());
                    editor.change_text(&range, change, true);
                });
            }
            self.typing = Some(Arc::new(props));
            return true;
        }
        let (ranges, marks) = self.format_ranges();
        if !ranges.iter().all(|range| self.can_format(range)) {
            return false;
        }
        self.change(Action::Format, |editor| {
            for range in &ranges {
                editor.change_text(range, change, marks);
            }
        });
        true
    }

    /// Gives a part of the text properties, whatever is selected.
    pub fn format_range(&mut self, range: &TextRange, over: &RunProps) -> bool {
        if !self.can_format(range) {
            return false;
        }
        self.change(Action::Format, |editor| {
            editor.change_text(
                range,
                &mut |props, base| props.change_over(over, base),
                false,
            );
        });
        true
    }

    /// The properties text has at a place when it has only its style.
    fn base_of(&mut self, position: &Position, props: &RunProps) -> RunProps {
        let Some(story) = self.document.story(position.story).cloned() else {
            return RunProps::default();
        };
        let resolver = self.resolver();
        let paragraph = resolver.paragraph_in(&story, &position.path);
        (*resolver.run(&styled_only(props), &paragraph)).clone()
    }

    /// The language of the text at a place.
    pub(super) fn language_at(&mut self, position: &Position) -> Option<Str> {
        let paragraph = self.paragraph_at(position)?;
        let run = paragraph.run_of(position.offset as usize);
        let props = run.map_or_else(|| paragraph.mark.clone(), |run| run.props.clone());
        let base = self.base_of(position, &props);
        match props.right_to_left.or(base.right_to_left) {
            Some(true) => props.language_complex.clone().or(base.language_complex),
            _ => props.language.clone().or(base.language),
        }
    }

    /// Changes the properties of text, run by run. `whole` also changes the marks of paragraphs
    /// that are in the range but for their mark.
    pub(crate) fn change_text(&mut self, range: &TextRange, change: RunChange, whole: bool) {
        let story = range.start.story;
        let Some(content) = self.document.story(story).cloned() else {
            return;
        };
        let tracked = self.tracks_changes().then(|| self.now());
        let mut changed = Changed::default();
        self.resolver();
        let resolver = self.resolver.take();
        for (path, paragraph) in content.paragraphs(&range.start.path, &range.end.path) {
            let Some((from, to, mark)) = range.in_paragraph(&path, paragraph.len()) else {
                continue;
            };
            let Some(resolver) = &resolver else { break };
            let format = resolver.paragraph_in(&content, &path);
            let mut change = |props: &mut RunProps| {
                let base = resolver.run(&styled_only(props), &format);
                let old = tracked.as_ref().map(|_| props.clone());
                change(props, &base);
                if let (Some(author), Some(old)) = (&tracked, old) {
                    note_change!(props, old, author);
                }
            };
            let mark = mark || (whole && from == 0 && to == paragraph.len());
            // What is in an equation, and text with small text over it, have their own properties.
            let has_own =
                |(_, run): (usize, &Run)| equation_of(run).is_some() || ruby_of(run).is_some();
            let document = paragraph
                .spans()
                .any(has_own)
                .then(|| self.document.clone());
            self.update_paragraph(story, &path, |paragraph| {
                paragraph.change_runs(from..to, &mut |run| {
                    changed.apply(&mut run.props, &format, &mut change);
                    if let (Some(document), Some(equation)) = (&document, equation_of(run)) {
                        let new = equation.with_format(document, &mut |props| {
                            change(props);
                            // The mark of the change is on the run.
                            props.change = None;
                        });
                        run.content = Content::Object(Arc::new(Object::Equation(new)));
                    }
                    if let (Some(document), Some(ruby)) = (&document, ruby_of(run)) {
                        let mut size =
                            |props: &Arc<RunProps>| resolver.run(props, &format).size.unwrap_or(20);
                        let new = ruby.with_format(document, &mut size, &mut change);
                        run.content = Content::Object(Arc::new(Object::Ruby(new)));
                    }
                });
                if mark {
                    changed.apply(&mut paragraph.mark, &format, &mut change);
                }
            });
        }
        self.resolver = resolver;
    }

    // ----- Paragraphs -----

    /// The paragraphs that the selection touches.
    pub(crate) fn selected_paragraphs(&self) -> Vec<Path> {
        let Some(story) = self.document.story(self.selection.focus.story) else {
            return Vec::new();
        };
        let mut paths: Vec<Path> = Vec::new();
        for range in self.selection.ranges(&self.document) {
            for (path, _) in story.paragraphs(&range.start.path, &range.end.path) {
                // The paragraph behind a selected mark is not meant.
                let behind =
                    range.end.offset == 0 && path == range.end.path && path != range.start.path;
                if !behind && paths.last() != Some(&path) {
                    paths.push(path);
                }
            }
        }
        paths
    }

    /// Gives the selected paragraphs properties.
    pub fn format_paragraphs(&mut self, over: &ParagraphProps) -> bool {
        self.change_paragraphs(Action::ParagraphFormat, &mut |props, base| {
            props.change_over(over, base);
        })
    }

    /// Changes the properties of the selected paragraphs. The change gets those of each, and
    /// what it would have with its style and its list alone.
    pub(crate) fn change_paragraphs(
        &mut self,
        action: Action,
        change: &mut dyn FnMut(&mut ParagraphProps, &ParagraphProps),
    ) -> bool {
        let in_shapes = self.in_shapes(Looks::Paragraphs, action, &mut |editor| {
            editor.change_paragraphs(action, change)
        });
        if let Some(is_done) = in_shapes {
            return is_done;
        }
        let paths = self.selected_paragraphs();
        let ranges = self.selection.ranges(&self.document);
        if paths.is_empty() || !ranges.iter().all(|range| self.can_format(range)) {
            return false;
        }
        let story = self.selection.focus.story;
        self.change(action, |editor| {
            editor.change_paragraphs_at(story, &paths, change);
        });
        true
    }

    pub(crate) fn change_paragraphs_at(
        &mut self,
        story: StoryId,
        paths: &[Path],
        change: &mut dyn FnMut(&mut ParagraphProps, &ParagraphProps),
    ) {
        let Some(content) = self.document.story(story).cloned() else {
            return;
        };
        let tracked = self.tracks_changes().then(|| self.now());
        self.resolver();
        let Some(resolver) = self.resolver.take() else {
            return;
        };
        let mut known: FxHashMap<usize, Arc<ParagraphProps>> = FxHashMap::default();
        for path in paths {
            let Some(paragraph) = content.paragraph(path) else {
                continue;
            };
            let cell = resolver.paragraph_in(&content, path).cell().cloned();
            let key = Arc::as_ptr(&paragraph.props) as usize;
            let new = match known.get(&key).filter(|_| cell.is_none()) {
                Some(new) => new.clone(),
                None => {
                    let styled = Arc::new(ParagraphProps {
                        style: paragraph.props.style.clone(),
                        list: paragraph.props.list,
                        ..ParagraphProps::default()
                    });
                    let base = resolver.paragraph(&styled, cell.as_ref());
                    let mut new = (*paragraph.props).clone();
                    change(&mut new, &base.props);
                    if let Some(author) = &tracked {
                        note_change!(new, (*paragraph.props).clone(), author);
                    }
                    let new = if new == *paragraph.props {
                        paragraph.props.clone()
                    } else {
                        Arc::new(new)
                    };
                    if cell.is_none() {
                        known.insert(key, new.clone());
                    }
                    new
                }
            };
            if !Arc::ptr_eq(&new, &paragraph.props) {
                self.update_paragraph(story, path, |paragraph| paragraph.props = new);
            }
        }
        self.resolver = Some(resolver);
    }

    /// Moves the selected paragraphs to the next or the previous stop of the default tabs, and
    /// paragraphs of lists to another level.
    pub fn change_indent(&mut self, deeper: bool) -> bool {
        let in_shapes = self.in_shapes(Looks::Paragraphs, Action::Indent, &mut |editor| {
            editor.change_indent(deeper)
        });
        if let Some(is_done) = in_shapes {
            return is_done;
        }
        if self.in_list() {
            return self.change_level(deeper);
        }
        let step = self.document.settings.default_tab().max(1);
        self.change_paragraphs(Action::Indent, &mut |props, base| {
            let indent = props.indent_start.or(base.indent_start).unwrap_or(0);
            let indent = if deeper {
                (indent.div_euclid(step) + 1) * step
            } else {
                ((indent - 1).div_euclid(step) * step).max(0)
            };
            let over = ParagraphProps {
                indent_start: Some(indent),
                ..ParagraphProps::default()
            };
            props.change_over(&over, base);
        })
    }

    /// Gives the selected paragraphs these tab stops and no others. Those of a style that are not
    /// among them are cleared.
    pub fn set_tabs(&mut self, tabs: &[Tab]) -> bool {
        self.change_paragraphs(Action::ParagraphFormat, &mut |props, base| {
            let below = base.tabs.as_deref().unwrap_or_default();
            let below = below.iter().filter(|tab| tab.kind != TabKind::Clear);
            let is_new = |tab: &&Tab| !below.clone().any(|known| known == *tab);
            let mut own: Vec<Tab> = tabs.iter().filter(is_new).copied().collect();
            let is_gone = |tab: &&Tab| !tabs.iter().any(|new| new.position == tab.position);
            own.extend(below.clone().filter(is_gone).map(|tab| Tab {
                kind: TabKind::Clear,
                ..*tab
            }));
            own.sort_by_key(|tab| tab.position);
            props.tabs = (!own.is_empty()).then_some(own);
        })
    }

    // ----- Styles -----

    /// Gives the selection a style: paragraphs one for paragraphs, text one for characters. A
    /// style for both is given to the text when only a part of one paragraph is selected.
    pub fn set_style(&mut self, id: &str) -> bool {
        let Some(style) = self.document.styles.get(id).cloned() else {
            return false;
        };
        match style.kind {
            StyleKind::Character => self.set_character_style(&style),
            StyleKind::Table => self.set_table_style(id),
            StyleKind::Numbering => match style.props.paragraph.list.and_then(|list| list.list) {
                Some(list) => self.set_list(list),
                None => false,
            },
            StyleKind::Paragraph => {
                let range = self.selection.range();
                let part = !self.selection.is_caret()
                    && range.start.path == range.end.path
                    && self.paragraph_at(&range.start).is_some_and(|paragraph| {
                        (range.start.offset, range.end.offset) != (0, paragraph.len() as u32)
                    });
                let linked = style
                    .link
                    .as_deref()
                    .and_then(|link| self.document.styles.get(link))
                    .filter(|link| part && link.kind == StyleKind::Character)
                    .cloned();
                match linked {
                    Some(link) => self.set_character_style(&link),
                    None => self.set_paragraph_style(&style),
                }
            }
        }
    }

    fn set_character_style(&mut self, style: &Style) -> bool {
        let id = (!style.default).then(|| style.id.clone());
        self.change_runs(&mut |props, _| {
            // A style replaces the formatting it states itself.
            props.clear(&style.props.run);
            props.style.clone_from(&id);
        })
    }

    fn set_paragraph_style(&mut self, style: &Style) -> bool {
        let in_shapes = self.in_shapes(Looks::Paragraphs, Action::Style, &mut |editor| {
            editor.set_paragraph_style(style)
        });
        if let Some(is_done) = in_shapes {
            return is_done;
        }
        let id = (!style.default).then(|| style.id.clone());
        let paths = self.selected_paragraphs();
        let ranges = self.selection.ranges(&self.document);
        if paths.is_empty() || !ranges.iter().all(|range| self.can_format(range)) {
            return false;
        }
        let story = self.selection.focus.story;
        self.change(Action::Style, |editor| {
            editor.change_paragraphs_at(story, &paths, &mut |props, _| {
                *props = ParagraphProps {
                    style: id.clone(),
                    frame: props.frame.take(),
                    right_to_left: props.right_to_left,
                    change: props.change.take(),
                    ..ParagraphProps::default()
                };
            });
            // Formatting that most of a paragraph has goes with its old style; single words keep
            // theirs.
            for path in &paths {
                editor.drop_common_format(story, path);
            }
        });
        self.typing = None;
        true
    }

    /// Takes off the direct formatting that more than half of the text of a paragraph has.
    fn drop_common_format(&mut self, story: StoryId, path: &Path) {
        let Some(paragraph) = self
            .document
            .story(story)
            .and_then(|story| story.paragraph(path))
        else {
            return;
        };
        let mut lengths: Vec<(Arc<RunProps>, usize)> = Vec::new();
        for run in &paragraph.runs {
            match lengths.iter_mut().find(|(props, _)| *props == run.props) {
                Some((_, length)) => *length += run.length as usize,
                None => lengths.push((run.props.clone(), run.length as usize)),
            }
        }
        let most = lengths
            .iter()
            .find(|(_, length)| length * 2 > paragraph.len())
            .map(|(props, _)| (**props).clone());
        let Some(mut most) =
            most.or_else(|| paragraph.is_empty().then(|| (*paragraph.mark).clone()))
        else {
            return;
        };
        most.style = None;
        most.language = None;
        most.language_east_asia = None;
        most.language_complex = None;
        most.right_to_left = None;
        most.change = None;
        if most.is_empty() {
            return;
        }
        let range = TextRange {
            start: Position::new(story, path.clone(), 0),
            end: Position::new(story, path.clone(), paragraph.len()),
        };
        self.change_text(
            &range,
            &mut |props, _| {
                if props.common(&most).without(&RunProps::default()) == most {
                    props.clear(&most);
                }
            },
            true,
        );
    }

    // ----- The format of the selection -----

    /// The formatting of the selected text, or of the text that would be typed. For selected
    /// shapes that of the text in them.
    pub fn format(&mut self) -> Format {
        let shapes = self.shape_stories(Looks::Characters);
        if !shapes.is_empty() {
            return self.format_in_shapes(&shapes);
        }
        let story_id = self.selection.focus.story;
        let Some(story) = self.document.story(story_id).cloned() else {
            return Format::default();
        };
        let ranges = self.selection.ranges(&self.document);
        let caret = self.selection.is_caret().then(|| self.typing_props());
        let paths = self.selected_paragraphs();
        let resolver = self.resolver();
        let mut reader = FormatReader::new(resolver);
        for path in &paths {
            reader.add_paragraph(&story, path);
        }
        if let Some(typing) = caret {
            let paragraph = resolver.paragraph_in(&story, &ranges[0].start.path);
            reader.add_run(&typing, &paragraph);
            return reader.finish();
        }
        for range in &ranges {
            reader.add_range(&story, range, ranges.len() > 1);
        }
        reader.finish()
    }

    fn format_in_shapes(&mut self, shapes: &[StoryId]) -> Format {
        self.resolver();
        let Some(resolver) = self.resolver.take() else {
            return Format::default();
        };
        let mut reader = FormatReader::new(&resolver);
        let all = |id: StoryId| TextRange {
            start: self.document.start_of(id),
            end: self.document.end_of(id),
        };
        let around = self.shape_stories(Looks::Paragraphs).is_empty();
        if around {
            let story = self.document.story(self.selection.focus.story);
            for (story, path) in story.iter().flat_map(|story| {
                let paths = self.selected_paragraphs().into_iter();
                paths.map(move |path| (story, path))
            }) {
                reader.add_paragraph(story, &path);
            }
        }
        for id in shapes {
            let (Some(story), range) = (self.document.story(*id), all(*id)) else {
                continue;
            };
            if !around {
                for (path, _) in story.paragraphs(&range.start.path, &range.end.path) {
                    reader.add_paragraph(story, &path);
                }
            }
            reader.add_range(story, &range, true);
        }
        let format = reader.finish();
        self.resolver = Some(resolver);
        format
    }
}

/// The properties with the character style only.
fn styled_only(props: &RunProps) -> Arc<RunProps> {
    Arc::new(RunProps {
        style: props.style.clone(),
        ..RunProps::default()
    })
}

/// Collects what runs and paragraphs have in common.
struct FormatReader<'r> {
    resolver: &'r Resolver,
    format: Option<Format>,
    run: Option<RunProps>,
    fonts: [Option<Option<Str>>; 2],
    seen: rustc_hash::FxHashSet<(usize, usize)>,
    paragraphs: rustc_hash::FxHashSet<usize>,
}

impl Format {
    /// The formatting that text has with the properties of a paragraph and of a run, such as the
    /// ones that only name a style.
    pub fn of(resolver: &Resolver, paragraph: &Arc<ParagraphProps>, run: &Arc<RunProps>) -> Self {
        let format = resolver.paragraph(paragraph, None);
        let mut reader = FormatReader::new(resolver);
        let mut props = ParagraphProps::usual();
        props.apply(&format.props);
        reader.format = Some(Self {
            paragraph: props,
            paragraph_style: paragraph.style.clone(),
            list: Some(format.list),
            ..Self::default()
        });
        reader.add_run(run, &format);
        reader.finish()
    }
}

impl<'r> FormatReader<'r> {
    fn new(resolver: &'r Resolver) -> Self {
        Self {
            resolver,
            format: None,
            run: None,
            fonts: [None, None],
            seen: Default::default(),
            paragraphs: Default::default(),
        }
    }

    fn add_paragraph(&mut self, story: &Story, path: &Path) {
        let Some(paragraph) = story.paragraph(path) else {
            return;
        };
        let format = self.resolver.paragraph_in(story, path);
        if !self.paragraphs.insert(Arc::as_ptr(&format) as usize) {
            return;
        }
        let mut props = ParagraphProps::usual();
        props.apply(&format.props);
        let style = self.resolver.paragraph_style(&paragraph.props).clone();
        let list = format.list;
        match &mut self.format {
            None => {
                self.format = Some(Format {
                    paragraph: props,
                    paragraph_style: Some(style),
                    list: Some(list),
                    ..Format::default()
                });
            }
            Some(known) => {
                known.paragraph = known.paragraph.common(&props);
                known.paragraph_style.take_if(|known| *known != style);
                known.list.take_if(|known| *known != list);
            }
        }
    }

    /// Adds the text in a range; `empty` also adds paragraphs without any.
    fn add_range(&mut self, story: &Story, range: &TextRange, empty: bool) {
        for (path, paragraph) in story.paragraphs(&range.start.path, &range.end.path) {
            let Some((from, to, mark)) = range.in_paragraph(&path, paragraph.len()) else {
                continue;
            };
            let format = self.resolver.paragraph_in(story, &path);
            for (start, run) in paragraph.spans() {
                if start < to && start + run.length as usize > from {
                    self.add_run(&run.props, &format);
                }
            }
            if paragraph.is_empty() && (mark || empty) {
                self.add_run(&paragraph.mark, &format);
            }
        }
    }

    fn add_run(&mut self, props: &Arc<RunProps>, paragraph: &Arc<ParagraphFormat>) {
        let key = (Arc::as_ptr(props) as usize, Arc::as_ptr(paragraph) as usize);
        if !self.seen.insert(key) {
            return;
        }
        let mut run = RunProps::usual();
        run.apply(&self.resolver.run(props, paragraph));
        run.change = None;
        let name = |font: &Option<FontRef>| font.as_ref().map(|font| self.resolver.font(font));
        let fonts = [name(&run.font_ascii), name(&run.font_east_asia)];
        let style = props.style.clone();
        let format = self.format.get_or_insert_default();
        match &mut self.run {
            None => {
                self.fonts = fonts.map(Some);
                format.character_style = Some(style);
                self.run = Some(run);
            }
            Some(known) => {
                *known = known.common(&run);
                for (known, font) in self.fonts.iter_mut().zip(fonts) {
                    known.take_if(|known| *known != font);
                }
                format.character_style.take_if(|known| *known != style);
            }
        }
    }

    fn finish(self) -> Format {
        let mut format = self.format.unwrap_or_default();
        format.run = self.run.unwrap_or_default();
        let [font, east_asia] = self.fonts;
        format.font = font.flatten();
        format.font_east_asia = east_asia.flatten();
        format
    }
}

/// The sizes that are offered, in half-points.
pub const SIZES: [i32; 16] = [
    16, 18, 20, 22, 24, 28, 32, 36, 40, 44, 48, 52, 56, 72, 96, 144,
];

/// The next of the usual sizes of text in half-points, or the size by one point for `fine`.
pub fn next_size(size: i32, larger: bool, fine: bool) -> i32 {
    let next = if fine {
        size + if larger { 2 } else { -2 }
    } else if larger {
        SIZES
            .into_iter()
            .find(|other| *other > size)
            .unwrap_or((size / 20 + 1) * 20)
    } else if size > 144 {
        ((size - 1) / 20 * 20).max(144)
    } else {
        SIZES
            .into_iter()
            .rev()
            .find(|other| *other < size)
            .unwrap_or(size - 2)
    };
    next.clamp(2, 3276)
}
