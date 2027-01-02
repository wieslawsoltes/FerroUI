//! Paragraphs.

use super::css::{self, Css};
use super::{escape, Writer};
use crate::content::*;
use crate::props::*;
use crate::resolve::{label, ParagraphFormat};
use crate::Str;
use smallvec::SmallVec;
use std::fmt::Write;
use std::sync::Arc;

/// The indents of a paragraph in twips.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Indents {
    pub left: i32,
    pub right: i32,
    pub first: i32,
}

/// Where a paragraph is, as far as its margins depend on it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Around {
    /// The left edge of what is around it.
    pub left: i32,
    /// The paragraph is the first and the last one in a box that has the margins.
    pub boxed: Option<(bool, bool)>,
    /// An item of a list has its number outside.
    pub is_item: bool,
    /// The space above and the one below are not seen.
    pub joins: [bool; 2],
}

/// The tag and the class of a paragraph.
struct Tag {
    name: &'static str,
    class: Option<Str>,
}

pub(super) fn indents(props: &ParagraphProps, size: i32) -> Indents {
    // Characters are as wide as the text is high.
    let of = |value: Option<i32>, chars: Option<i32>| match chars {
        Some(chars) if chars != 0 => chars * size / 10,
        _ => value.unwrap_or(0),
    };
    let start = of(props.indent_start, props.indent_start_chars);
    let end = of(props.indent_end, props.indent_end_chars);
    let is_rtl = props.right_to_left == Some(true);
    let first = of(props.first_line, props.first_line_chars);
    Indents {
        left: if is_rtl { end } else { start },
        right: if is_rtl { start } else { end },
        first,
    }
}

impl Writer<'_, '_> {
    /// Writes a paragraph. `boxed` says whether it is the first and the last one in a box.
    pub(super) fn paragraph(
        &mut self,
        paragraph: &Paragraph,
        format: &Arc<ParagraphFormat>,
        boxed: Option<(bool, bool)>,
    ) {
        let props = &format.props;
        self.line_start = match props.right_to_left {
            Some(true) => 0,
            _ => props.indent_start.unwrap_or(0) + props.first_line.unwrap_or(0).max(0),
        };
        let numbers = format
            .list
            .and_then(|(list, level)| self.counters.count(&self.resolver, list, level));
        if let (Some(item), Some(numbers)) = (self.list_item(format), &numbers) {
            self.item(paragraph, format, &item, numbers);
            return;
        }
        self.close_lists(0);
        let tag = self.tag_of(format);
        let (base, own, heading) = self.base(format);
        let around = Around {
            boxed,
            joins: self.joins,
            ..Around::default()
        };
        let (usual, _) = self.usual(&format.props);
        let mut css = self.paragraph_css(&format.props, &usual, base.size.unwrap_or(20), around);
        css.extend(if tag.name == "p" { &own } else { &heading });
        let number = numbers.and_then(|numbers| self.shown_number(format, &numbers, &mut css));
        self.out.push('<');
        self.out.push_str(tag.name);
        self.attributes(&tag.class, &format.props, &css);
        self.out.push('>');
        if let Some(number) = number {
            self.out.push_str(&number);
        }
        if !self.content(paragraph, format) {
            self.empty_content(paragraph, format);
        }
        let _ = writeln!(self.out, "</{}>", tag.name);
        self.write_boxes();
    }

    /// Writes the text of a paragraph that does not end in the page.
    pub(super) fn inline_paragraph(
        &mut self,
        paragraph: &Paragraph,
        format: &Arc<ParagraphFormat>,
    ) {
        if let Some((list, level)) = format.list {
            self.counters.count(&self.resolver, list, level);
        }
        if paragraph.text.is_empty() {
            return;
        }
        let (_, own, _) = self.base(format);
        self.out.push_str("<span style=\"");
        self.out.push_str(&own);
        self.out.push_str("\">");
        self.content(paragraph, format);
        self.out.push_str("</span>");
        self.write_boxes();
    }

    /// Writes the boxes of text that were in a paragraph.
    pub(super) fn write_boxes(&mut self) {
        for text in std::mem::take(&mut self.boxes) {
            self.out.push_str(&text);
        }
    }

    pub(super) fn attributes(&mut self, class: &Option<Str>, props: &ParagraphProps, css: &Css) {
        if let Some(class) = class {
            let _ = write!(self.out, " class=\"{class}\"");
        }
        if props.right_to_left == Some(true) {
            self.out.push_str(" dir=\"rtl\"");
        }
        if !css.is_empty() {
            self.out.push_str(" style=\"");
            self.out.push_str(&css.0);
            self.out.push('"');
        }
    }

    fn tag_of(&mut self, format: &ParagraphFormat) -> Tag {
        let id = self.resolver.paragraph_style(&format.props).clone();
        let level = self
            .resolver
            .styles()
            .get(&id)
            .and_then(|style| style.heading_level());
        let name = match level {
            Some(1) => "h1",
            Some(2) => "h2",
            Some(3) => "h3",
            Some(4) => "h4",
            Some(5) => "h5",
            Some(6) => "h6",
            _ => "p",
        };
        let class = self.class_of(&id).filter(|_| !self.options.plain);
        if name != "p" {
            return Tag { name, class: None };
        }
        Tag { name, class }
    }

    /// Whether a paragraph is an element of a list, and not a heading with a number.
    pub(super) fn is_heading(&self, format: &ParagraphFormat) -> bool {
        let id = self.resolver.paragraph_style(&format.props);
        let style = self.resolver.styles().get(id);
        style.is_some_and(|style| style.heading_level().is_some())
    }

    /// The number in front of a paragraph that is no item of a list, as Word writes it.
    fn shown_number(
        &mut self,
        format: &Arc<ParagraphFormat>,
        numbers: &SmallVec<[i32; 9]>,
        css: &mut Css,
    ) -> Option<String> {
        let (list, level) = format.list?;
        let text = label(&self.resolver, list, level, numbers);
        if !self.options.plain {
            let name = self.word_list(list, level)?;
            css.add("mso-list", &name);
        }
        if text.is_empty() {
            return None;
        }
        let mut out = String::new();
        if !self.options.plain {
            out.push_str("<!--[if !supportLists]--><span style=\"mso-list:Ignore\">");
        }
        escape(&self.shown_sign(list, level, &text), &mut out);
        let space = match format.props.first_line.unwrap_or(0) {
            hanging if hanging < 0 => {
                let free = -hanging / 20 - 6 * text.chars().count() as i32;
                (free / 4).clamp(2, 20) as usize
            }
            _ => 2,
        };
        out.push_str("<span style=\"font:7pt 'Times New Roman'\">");
        for _ in 1..space {
            out.push_str("&nbsp;");
        }
        out.push_str(" </span>");
        if !self.options.plain {
            out.push_str("</span><!--[endif]-->");
        }
        Some(out)
    }

    /// What the style of a paragraph says, which the rule for its class repeats.
    pub(super) fn usual(&mut self, props: &ParagraphProps) -> (Arc<ParagraphProps>, Arc<RunProps>) {
        if self.options.plain {
            return Default::default();
        }
        let id = self.resolver.paragraph_style(props).clone();
        if let Some(known) = self.usuals.get(&id) {
            return known.clone();
        }
        let props = Arc::new(ParagraphProps {
            style: Some(id.clone()),
            ..ParagraphProps::default()
        });
        let format = self.resolver.paragraph(&props, None);
        let run = self.resolver.run(&self.plain_run, &format);
        let usual = (Arc::new(format.props.clone()), run);
        self.usuals.insert(id, usual.clone());
        usual
    }

    /// The properties of a paragraph without those of its text. What only `usual` has is taken
    /// back.
    pub(super) fn paragraph_css(
        &self,
        props: &ParagraphProps,
        usual: &ParagraphProps,
        size: i32,
        around: Around,
    ) -> Css {
        let mut css = Css::default();
        let plain = self.options.plain;
        let on = |value: Option<bool>| value == Some(true);
        let indents = indents(props, size);
        let (mut top, mut bottom) = (space(props, true), space(props, false));
        let (mut left, mut right) = (indents.left, indents.right);
        if on(props.right_to_left) {
            right -= around.left;
        } else {
            left -= around.left;
        }
        let (is_first, is_last) = around.boxed.unwrap_or((true, true));
        let hides = |joins: bool, space: i32| (joins && space != 0).then_some(space);
        let hidden = [
            hides(around.joins[0] || !is_first, top),
            hides(around.joins[1] || !is_last, bottom),
        ];
        // The space between paragraphs in the same box belongs to the box.
        let inner = [
            (is_first, around.joins[0], top),
            (is_last, around.joins[1], bottom),
        ]
        .map(|(is_edge, joins, space)| if is_edge || joins { 0 } else { space });
        if hidden[0].is_some() {
            top = 0;
        }
        if hidden[1].is_some() {
            bottom = 0;
        }
        css.name("margin");
        for (index, side) in [top, right, bottom, left].into_iter().enumerate() {
            if index > 0 {
                css.0.push(' ');
            }
            css::points(&mut css.0, f64::from(side) / 20.0);
        }
        if !plain {
            for (is_auto, was_auto, name, value, hidden) in [
                (
                    props.before_auto,
                    usual.before_auto,
                    "mso-margin-top-alt",
                    top,
                    hidden[0],
                ),
                (
                    props.after_auto,
                    usual.after_auto,
                    "mso-margin-bottom-alt",
                    bottom,
                    hidden[1],
                ),
            ] {
                if on(is_auto) {
                    css.add(name, "auto");
                } else if on(was_auto) || hidden.is_some() {
                    css.points(name, hidden.unwrap_or(value));
                }
            }
            if on(props.contextual_spacing) != on(usual.contextual_spacing) {
                let is_on = on(props.contextual_spacing);
                css.add("mso-add-space", if is_on { "auto" } else { "none" });
            }
        }
        let first = if around.is_item && indents.first < 0 {
            0
        } else {
            indents.first
        };
        if first != 0 || usual.first_line.unwrap_or(0) != 0 {
            css.points("text-indent", first);
        }
        let align = alignment(props);
        if !align.is_empty() {
            css.add("text-align", align);
        } else if !alignment(usual).is_empty() {
            let is_rtl = on(props.right_to_left);
            css.add("text-align", if is_rtl { "right" } else { "left" });
        }
        let has_line = usual.line.is_some_and(|line| line != 0);
        if let Some(line) = props
            .line
            .filter(|line| *line != 0)
            .or(has_line.then_some(240))
        {
            css.name("line-height");
            match props.line_rule.unwrap_or(LineRule::Auto) {
                LineRule::Auto if line == 240 => css.0.push_str("normal"),
                LineRule::Auto => {
                    let share = f64::from(line.abs()) / 2.4;
                    let _ = write!(css.0, "{}%", (share * 10.0).round() / 10.0);
                }
                rule => {
                    css::points(&mut css.0, f64::from(line.abs()) / 20.0);
                    if rule == LineRule::Exact && !plain {
                        css.add("mso-line-height-rule", "exactly");
                    }
                }
            }
        }
        for (own, usual, name, value) in [
            (
                props.page_break_before,
                usual.page_break_before,
                "page-break-before",
                "always",
            ),
            (
                props.keep_next,
                usual.keep_next,
                "page-break-after",
                "avoid",
            ),
            (
                props.keep_lines,
                usual.keep_lines,
                "page-break-inside",
                "avoid",
            ),
        ] {
            if on(own) || on(usual) {
                css.add(name, if on(own) { value } else { "auto" });
            }
        }
        let borders = props.borders.as_deref();
        let back = props.shading.as_ref();
        if let Some(edges) = around.boxed {
            self.part_of_box(&mut css, props, edges, inner);
        } else {
            let is_bare = |borders: &ParagraphBorders| {
                [&borders.top, &borders.right, &borders.bottom, &borders.left]
                    .into_iter()
                    .flatten()
                    .all(|border| !border.is_visible())
            };
            let usual_borders = usual.borders.as_deref().filter(|borders| !is_bare(borders));
            if usual_borders.is_some() && borders != usual_borders {
                css.add("border", "none");
                css.add("padding", "0pt");
            }
            if let Some(borders) = borders.filter(|borders| !is_bare(borders)) {
                self.box_borders(&mut css, borders);
            }
            let is_seen = |shading: &&Shading| self.resolver.shade(shading).is_some();
            match back.filter(is_seen) {
                Some(shading) => css::shade(&self.resolver, &mut css, shading, plain),
                None if usual.shading.as_ref().filter(is_seen).is_some() => {
                    css.add("background", "transparent");
                }
                None => {}
            }
        }
        if plain {
            return css;
        }
        if props.widow_control == Some(false) {
            css.add("mso-pagination", "none");
        } else if usual.widow_control == Some(false) {
            css.add("mso-pagination", "widow-orphan");
        }
        match props.outline_level {
            Some(level) if level < 9 => {
                css.add("mso-outline-level", &(level + 1).to_string());
            }
            _ if usual.outline_level.is_some_and(|level| level < 9) => {
                css.add("mso-outline-level", "body-text");
            }
            _ => {}
        }
        if props.snap_to_grid == Some(false) {
            css.add("mso-layout-grid-align", "none");
        } else if usual.snap_to_grid == Some(false) {
            css.add("mso-layout-grid-align", "auto");
        }
        let has_tabs = |props: &ParagraphProps| {
            props
                .tabs
                .iter()
                .flatten()
                .any(|tab| tab.kind != TabKind::Clear)
        };
        if !has_tabs(props) && has_tabs(usual) {
            css.add("tab-stops", "none");
        }
        self.tab_stops(&mut css, props);
        css
    }

    fn tab_stops(&self, css: &mut Css, props: &ParagraphProps) {
        let mut is_first = true;
        for tab in props.tabs.iter().flatten() {
            let kind = match tab.kind {
                TabKind::Clear => continue,
                TabKind::Start => "",
                TabKind::Number => "list ",
                TabKind::Center => "center ",
                TabKind::End => "right ",
                TabKind::Decimal => "decimal ",
                TabKind::Bar => "bar ",
            };
            let leader = match tab.leader {
                TabLeader::None => "",
                TabLeader::Dot => "dotted ",
                TabLeader::Hyphen => "dashed ",
                TabLeader::Underscore => "lined ",
                TabLeader::Heavy => "thick ",
                TabLeader::MiddleDot => "middot ",
            };
            if std::mem::take(&mut is_first) {
                css.name("tab-stops");
            } else {
                css.0.push(' ');
            }
            css.0.push_str(kind);
            css.0.push_str(leader);
            let _ = write!(css.0, "{}pt", f64::from(tab.position) / 20.0);
        }
    }

    /// The borders of an element and their distance from its text.
    fn box_borders(&self, css: &mut Css, borders: &ParagraphBorders) {
        let sides = [
            borders.top.as_ref(),
            borders.right.as_ref(),
            borders.bottom.as_ref(),
            borders.left.as_ref(),
        ]
        .map(|side| side.filter(|border| border.is_visible()));
        css::borders(&self.resolver, css, sides, self.options.plain);
        css.name("padding");
        for (index, side) in sides.into_iter().enumerate() {
            if index > 0 {
                css.0.push(' ');
            }
            css::points(&mut css.0, side.map_or(0.0, |side| f64::from(side.space)));
        }
        let between = borders
            .between
            .as_ref()
            .filter(|border| border.is_visible());
        if let Some(between) = between.filter(|_| !self.options.plain) {
            css.name("mso-border-between");
            css::exact_side(&self.resolver, &mut css.0, between);
        }
    }

    /// The borders and the background of one of several paragraphs in the same box. No element is
    /// around them: LibreOffice would draw the borders around each line.
    fn part_of_box(
        &self,
        css: &mut Css,
        props: &ParagraphProps,
        (is_first, is_last): (bool, bool),
        inner: [i32; 2],
    ) {
        let plain = self.options.plain;
        let none = ParagraphBorders::default();
        let borders = props.borders.as_deref().unwrap_or(&none);
        let visible = |border: &'_ Option<Border>| border.as_ref().is_some_and(Border::is_visible);
        let all = [&borders.top, &borders.right, &borders.bottom, &borders.left]
            .map(|border| border.as_ref().filter(|border| border.is_visible()));
        let between = borders
            .between
            .as_ref()
            .filter(|_| visible(&borders.between));
        css::borders(
            &self.resolver,
            css,
            [
                all[0].filter(|_| is_first),
                all[1],
                if is_last { all[2] } else { between },
                all[3],
            ],
            true,
        );
        let space = all.map(|side| side.map_or(0, |side| i32::from(side.space) * 20));
        let lengths = |css: &mut Css, name: &str, all: [i32; 4]| {
            css.name(name);
            for (index, side) in all.into_iter().enumerate() {
                if index > 0 {
                    css.0.push(' ');
                }
                css::points(&mut css.0, f64::from(side) / 20.0);
            }
        };
        let shown = [
            if is_first { space[0] } else { inner[0] },
            space[1],
            if is_last { space[2] } else { inner[1] },
            space[3],
        ];
        lengths(css, "padding", shown);
        if !plain {
            // Word joins boxes that are the same.
            if all.iter().all(|side| side.is_some() && *side == all[0]) {
                css.name("mso-border-alt");
                if let Some(border) = all[0] {
                    css::exact_side(&self.resolver, &mut css.0, border);
                }
            } else {
                for (name, border) in ["top", "right", "bottom", "left"].into_iter().zip(all) {
                    if let Some(border) = border {
                        css.name(&format!("mso-border-{name}-alt"));
                        css::exact_side(&self.resolver, &mut css.0, border);
                    }
                }
            }
            if let Some(between) = between {
                css.name("mso-border-between");
                css::exact_side(&self.resolver, &mut css.0, between);
            }
            lengths(css, "mso-padding-alt", space);
        }
        if let Some(shading) = &props.shading {
            css::shade(&self.resolver, css, shading, plain);
        }
    }

    /// The place of a frame as Word states it.
    pub(super) fn frame_css(&self, css: &mut Css, frame: &Frame) {
        match frame.drop_cap {
            Some(DropCap::Drop) => css.add("mso-element", "dropcap-dropped"),
            Some(DropCap::Margin) => css.add("mso-element", "dropcap-in-margin"),
            _ => css.add("mso-element", "frame"),
        }
        if let Some(lines) = frame.lines.filter(|_| frame.drop_cap.is_some()) {
            let _ = write!(css.0, ";mso-element-dropcap-lines:{lines}");
        }
        for (name, value) in [
            ("mso-element-frame-width", frame.width),
            ("mso-element-frame-height", frame.height),
            ("mso-element-frame-hspace", frame.horizontal_space),
            ("mso-element-frame-vspace", frame.vertical_space),
        ] {
            if let Some(value) = value {
                css.points(name, value);
            }
        }
        if let Some(wrap) = frame.wrap {
            css.add("mso-element-wrap", wrap.name());
        }
        if let Some(anchor) = frame.vertical_anchor {
            let name = match anchor {
                VerticalAnchor::Text => "paragraph",
                other => other.name(),
            };
            css.add("mso-element-anchor-vertical", name);
        }
        if let Some(anchor) = frame.horizontal_anchor {
            let name = match anchor {
                HorizontalAnchor::Text => "column",
                other => other.name(),
            };
            css.add("mso-element-anchor-horizontal", name);
        }
        for (name, place, align) in [
            ("mso-element-left", frame.x, frame.x_align),
            ("mso-element-top", frame.y, frame.y_align),
        ] {
            match (place, align) {
                (_, Some(align)) => css.add(name, align.name()),
                (Some(place), None) => css.points(name, place),
                _ => {}
            }
        }
        if frame.height_rule == Some(LineRule::Exact) {
            css.add("mso-height-rule", "exactly");
        }
    }
}

fn alignment(props: &ParagraphProps) -> &'static str {
    match props.justification {
        None | Some(Justification::Start) => "",
        Some(Justification::Center) => "center",
        Some(Justification::End) if props.right_to_left == Some(true) => "left",
        Some(Justification::End) => "right",
        Some(_) => "justify",
    }
}

/// The space above or below a paragraph in twips.
pub(super) fn space(props: &ParagraphProps, above: bool) -> i32 {
    let (value, lines, is_auto) = if above {
        (props.before, props.before_lines, props.before_auto)
    } else {
        (props.after, props.after_lines, props.after_auto)
    };
    match lines {
        _ if is_auto == Some(true) => 280,
        // A line is as high as one of the usual size.
        Some(lines) if lines != 0 => lines * 240 / 100,
        _ => value.unwrap_or(0),
    }
}
