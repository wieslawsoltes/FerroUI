//! The properties of text, paragraphs, tables and sections as markup, in the order the schema
//! asks for.

use super::write::PartWriter;
use super::W;
use crate::content::{Revision, RevisionKind};
use crate::props::*;
use crate::Str;
use ferroui_openxml::units::format_hex_color;
use ferroui_openxml::Ns;
use std::sync::Arc;

/// The element of a revision.
pub fn revision_name(kind: RevisionKind) -> &'static str {
    match kind {
        RevisionKind::Inserted => "ins",
        RevisionKind::Deleted => "del",
        RevisionKind::MovedFrom => "moveFrom",
        RevisionKind::MovedTo => "moveTo",
    }
}

fn format_rgb(color: &Color) -> String {
    match color {
        Color::Auto => "auto".into(),
        Color::Rgb(rgb) | Color::Theme { rgb, .. } => format_hex_color(*rgb),
    }
}

impl PartWriter<'_> {
    fn flag(&mut self, local: &str, value: Option<bool>) {
        match value {
            Some(true) => {
                self.out.empty(W, local);
            }
            Some(false) => {
                self.out.val(W, local, "0");
            }
            None => {}
        }
    }

    fn text_value(&mut self, local: &str, value: &Option<Str>) {
        if let Some(value) = value {
            self.out.val(W, local, value);
        }
    }

    fn int_value(&mut self, local: &str, value: Option<impl Into<i64>>) {
        if let Some(value) = value {
            self.out
                .start(W, local)
                .attr_int(W, "val", value.into())
                .end();
        }
    }

    fn attr_opt(&mut self, local: &str, value: Option<impl Into<i64>>) {
        if let Some(value) = value {
            self.out.attr_int(W, local, value.into());
        }
    }

    fn attr_on(&mut self, local: &str, value: bool) {
        if value {
            self.out.attr_ns(W, local, "1");
        }
    }

    fn attr_color(&mut self, color: &Color, names: [&str; 4]) {
        self.out.attr_ns(W, names[0], &format_rgb(color));
        if let Color::Theme {
            color, tint, shade, ..
        } = color
        {
            self.out.attr_ns(W, names[1], color.name());
            if let Some(tint) = tint {
                self.out.attr_ns(W, names[2], &format!("{tint:02X}"));
            }
            if let Some(shade) = shade {
                self.out.attr_ns(W, names[3], &format!("{shade:02X}"));
            }
        }
    }

    pub fn color_element(&mut self, ns: Ns, color: &Color) {
        self.out.start(ns, "color");
        self.attr_color(color, ["val", "themeColor", "themeTint", "themeShade"]);
        self.out.end();
    }

    pub fn border(&mut self, local: &str, border: &Option<Border>) {
        let Some(border) = border else { return };
        self.out.start(W, local).attr_ns(
            W,
            "val",
            border.art.as_deref().unwrap_or(border.kind.name()),
        );
        if border.is_visible() || border.size != 0 || border.space != 0 {
            self.out.attr_int(W, "sz", border.size.into()).attr_int(
                W,
                "space",
                border.space.into(),
            );
            self.attr_color(
                &border.color,
                ["color", "themeColor", "themeTint", "themeShade"],
            );
        }
        self.attr_on("shadow", border.shadow);
        self.attr_on("frame", border.frame);
        self.out.end();
    }

    fn shading(&mut self, shading: &Option<Shading>) {
        let Some(shading) = shading else { return };
        self.out
            .start(W, "shd")
            .attr_ns(W, "val", shading.pattern.name());
        self.attr_color(
            &shading.color,
            ["color", "themeColor", "themeTint", "themeShade"],
        );
        self.attr_color(
            &shading.fill,
            ["fill", "themeFill", "themeFillTint", "themeFillShade"],
        );
        self.out.end();
    }

    fn measure(&mut self, local: &str, measure: Option<Measure>) {
        let Some(measure) = measure else { return };
        let (value, kind) = match measure {
            Measure::Auto => (0, "auto"),
            Measure::Nil => (0, "nil"),
            Measure::Twips(twips) => (twips, "dxa"),
            Measure::Percent(percent) => (percent, "pct"),
        };
        self.out
            .start(W, local)
            .attr_int(W, "w", value.into())
            .attr_ns(W, "type", kind)
            .end();
    }

    /// Starts an element about a revision, with a number of its own.
    pub fn start_author(&mut self, local: &str, author: &Author) {
        let id = self.next_annotation();
        self.out
            .start(W, local)
            .attr_int(W, "id", id)
            .attr_ns(W, "author", &author.name);
        if let Some(date) = &author.date {
            self.out.attr_ns(W, "date", date);
        }
    }

    fn change<P>(
        &mut self,
        local: &str,
        change: &Option<Arc<PropertyChange<P>>>,
        write: impl FnOnce(&mut Self, &P),
    ) {
        if let Some(change) = change {
            self.start_author(local, &change.author);
            write(self, &change.old);
            self.out.end();
        }
    }

    fn extra(&mut self, extra: &[Arc<ferroui_openxml::Element>]) {
        for element in extra {
            self.element(element);
        }
    }

    pub fn run_props(&mut self, props: &RunProps) {
        if !props.is_empty() {
            self.run_props_element(props, &[]);
        }
    }

    pub fn run_props_element(&mut self, props: &RunProps, revisions: &[Arc<Revision>]) {
        self.out.start(W, "rPr");
        for revision in revisions {
            self.start_author(revision_name(revision.kind), &revision.author);
            self.out.end();
        }
        self.text_value("rStyle", &props.style);
        let fonts = [
            ("ascii", "asciiTheme", &props.font_ascii),
            ("hAnsi", "hAnsiTheme", &props.font_high_ansi),
            ("eastAsia", "eastAsiaTheme", &props.font_east_asia),
            ("cs", "cstheme", &props.font_complex),
        ];
        if props.font_hint.is_some() || fonts.iter().any(|(_, _, font)| font.is_some()) {
            self.out.start(W, "rFonts");
            if let Some(hint) = props.font_hint {
                self.out.attr_ns(W, "hint", hint.name());
            }
            for (name, theme, font) in fonts {
                match font {
                    Some(FontRef::Name(font)) => {
                        self.out.attr_ns(W, name, font);
                    }
                    Some(FontRef::Theme(font)) => {
                        self.out.attr_ns(W, theme, font.name());
                    }
                    None => {}
                }
            }
            self.out.end();
        }
        self.flag("b", props.bold);
        self.flag("bCs", props.bold_complex);
        self.flag("i", props.italic);
        self.flag("iCs", props.italic_complex);
        self.flag("caps", props.caps);
        self.flag("smallCaps", props.small_caps);
        self.flag("strike", props.strike);
        self.flag("dstrike", props.double_strike);
        self.flag("outline", props.outline);
        self.flag("shadow", props.shadow);
        self.flag("emboss", props.emboss);
        self.flag("imprint", props.imprint);
        self.flag("noProof", props.no_proof);
        self.flag("snapToGrid", props.snap_to_grid);
        self.flag("vanish", props.vanish);
        self.flag("webHidden", props.web_hidden);
        if let Some(color) = &props.color {
            self.color_element(W, color);
        }
        self.int_value("spacing", props.spacing);
        self.int_value("w", props.scale);
        self.int_value("kern", props.kern);
        self.int_value("position", props.position);
        self.int_value("sz", props.size);
        self.int_value("szCs", props.size_complex);
        if let Some(highlight) = props.highlight {
            self.out.val(W, "highlight", highlight.name());
        }
        if let Some(underline) = &props.underline {
            self.out
                .start(W, "u")
                .attr_ns(W, "val", underline.kind.name());
            if let Some(color) = &underline.color {
                self.attr_color(color, ["color", "themeColor", "themeTint", "themeShade"]);
            }
            self.out.end();
        }
        self.text_value("effect", &props.effect);
        self.border("bdr", &props.border);
        self.shading(&props.shading);
        if let Some(fit) = props.fit_text {
            self.out
                .start(W, "fitText")
                .attr_int(W, "val", fit.width.into())
                .attr_int(W, "id", fit.id)
                .end();
        }
        if let Some(vertical) = props.vertical {
            self.out.val(W, "vertAlign", vertical.name());
        }
        self.flag("rtl", props.right_to_left);
        self.flag("cs", props.complex);
        if let Some(emphasis) = props.emphasis {
            self.out.val(W, "em", emphasis.name());
        }
        let languages = [
            ("val", &props.language),
            ("eastAsia", &props.language_east_asia),
            ("bidi", &props.language_complex),
        ];
        if languages.iter().any(|(_, language)| language.is_some()) {
            self.out.start(W, "lang");
            for (name, language) in languages {
                if let Some(language) = language {
                    self.out.attr_ns(W, name, language);
                }
            }
            self.out.end();
        }
        if let Some(layout) = &props.east_asian_layout {
            self.out.start(W, "eastAsianLayout");
            self.attr_opt("id", layout.id);
            self.attr_on("combine", layout.combine);
            if let Some(brackets) = &layout.combine_brackets {
                self.out.attr_ns(W, "combineBrackets", brackets);
            }
            self.attr_on("vert", layout.vertical);
            self.attr_on("vertCompress", layout.vertical_compress);
            self.out.end();
        }
        self.flag("specVanish", props.special_vanish);
        self.flag("oMath", props.math);
        self.extra(props.effects.as_deref().unwrap_or_default());
        let ns = Ns::W14;
        if let Some(ligatures) = props.ligatures {
            self.out.val(ns, "ligatures", ligatures.name());
        }
        if let Some(form) = props.number_form {
            self.out.val(ns, "numForm", form.name());
        }
        if let Some(spacing) = props.number_spacing {
            self.out.val(ns, "numSpacing", spacing.name());
        }
        if let Some(sets) = &props.stylistic_sets {
            self.out.start(ns, "stylisticSets");
            for &set in sets {
                self.out
                    .start(ns, "styleSet")
                    .attr_int(ns, "id", set.into())
                    .end();
            }
            self.out.end();
        }
        if let Some(on) = props.contextual_alternates {
            self.out.val(ns, "cntxtAlts", if on { "1" } else { "0" });
        }
        self.extra(&props.extra);
        self.change("rPrChange", &props.change, |writer, old| {
            writer.run_props_element(old, &[])
        });
        self.out.end();
    }

    /// The properties of a paragraph without the element around them.
    pub fn paragraph_props_content(&mut self, props: &ParagraphProps) {
        self.text_value("pStyle", &props.style);
        self.flag("keepNext", props.keep_next);
        self.flag("keepLines", props.keep_lines);
        self.flag("pageBreakBefore", props.page_break_before);
        if let Some(frame) = &props.frame {
            self.frame(frame);
        }
        self.flag("widowControl", props.widow_control);
        if let Some(list) = props.list {
            self.out.start(W, "numPr");
            self.int_value("ilvl", list.level);
            self.int_value("numId", list.list);
            self.out.end();
        }
        self.flag("suppressLineNumbers", props.suppress_line_numbers);
        if let Some(borders) = &props.borders {
            self.out.start(W, "pBdr");
            self.border("top", &borders.top);
            self.border("left", &borders.left);
            self.border("bottom", &borders.bottom);
            self.border("right", &borders.right);
            self.border("between", &borders.between);
            self.border("bar", &borders.bar);
            self.out.end();
        }
        self.shading(&props.shading);
        if let Some(tabs) = &props.tabs {
            self.out.start(W, "tabs");
            for tab in tabs {
                self.out.start(W, "tab").attr_ns(W, "val", tab.kind.name());
                if tab.leader != TabLeader::None {
                    self.out.attr_ns(W, "leader", tab.leader.name());
                }
                self.out.attr_int(W, "pos", tab.position.into()).end();
            }
            self.out.end();
        }
        self.flag("suppressAutoHyphens", props.suppress_hyphens);
        self.flag("kinsoku", props.kinsoku);
        self.flag("wordWrap", props.word_wrap);
        self.flag("overflowPunct", props.overflow_punctuation);
        self.flag("topLinePunct", props.top_line_punctuation);
        self.flag("autoSpaceDE", props.auto_space_letters);
        self.flag("autoSpaceDN", props.auto_space_digits);
        self.flag("bidi", props.right_to_left);
        self.flag("adjustRightInd", props.adjust_right_indent);
        self.flag("snapToGrid", props.snap_to_grid);
        let spacing = [
            ("before", props.before),
            ("beforeLines", props.before_lines),
            ("beforeAutospacing", props.before_auto.map(i32::from)),
            ("after", props.after),
            ("afterLines", props.after_lines),
            ("afterAutospacing", props.after_auto.map(i32::from)),
            ("line", props.line),
        ];
        if props.line_rule.is_some() || spacing.iter().any(|(_, value)| value.is_some()) {
            self.out.start(W, "spacing");
            for (name, value) in spacing {
                self.attr_opt(name, value);
            }
            if let Some(rule) = props.line_rule {
                self.out.attr_ns(W, "lineRule", rule.name());
            }
            self.out.end();
        }
        let signed = |value: Option<i32>, plus: &'static str, minus: &'static str| match value {
            Some(value) if value < 0 => (minus, Some(-value)),
            value => (plus, value),
        };
        let indents = [
            ("left", props.indent_start),
            ("leftChars", props.indent_start_chars),
            ("right", props.indent_end),
            ("rightChars", props.indent_end_chars),
            signed(props.first_line, "firstLine", "hanging"),
            signed(props.first_line_chars, "firstLineChars", "hangingChars"),
        ];
        if indents.iter().any(|(_, value)| value.is_some()) {
            self.out.start(W, "ind");
            for (name, value) in indents {
                self.attr_opt(name, value);
            }
            self.out.end();
        }
        self.flag("contextualSpacing", props.contextual_spacing);
        self.flag("mirrorIndents", props.mirror_indents);
        self.flag("suppressOverlap", props.suppress_overlap);
        self.named("jc", props.justification.map(Justification::name));
        self.named(
            "textDirection",
            props.text_direction.map(TextDirection::name),
        );
        self.named(
            "textAlignment",
            props.text_alignment.map(TextAlignment::name),
        );
        self.text_value("textboxTightWrap", &props.textbox_tight_wrap);
        self.int_value("outlineLvl", props.outline_level);
        self.text_value("divId", &props.div_id);
        self.text_value("cnfStyle", &props.conditional_style);
        match props.collapsed {
            Some(true) => {
                self.out.empty(Ns::W15, "collapsed");
            }
            Some(false) => {
                self.out.val(Ns::W15, "collapsed", "0");
            }
            None => {}
        }
    }

    fn named(&mut self, local: &str, value: Option<&str>) {
        if let Some(value) = value {
            self.out.val(W, local, value);
        }
    }

    /// The properties of a style or a level of a list, which have no mark and no section.
    pub fn plain_paragraph_props(&mut self, props: &ParagraphProps) {
        if props.is_empty() {
            return;
        }
        self.out.start(W, "pPr");
        self.paragraph_props_content(props);
        self.extra(&props.extra);
        self.out.end();
    }

    pub fn paragraph_props(
        &mut self,
        props: &ParagraphProps,
        mark: &RunProps,
        revisions: &[Arc<Revision>],
        section: Option<&SectionProps>,
    ) {
        let has_mark = !mark.is_empty() || !revisions.is_empty();
        if props.is_empty() && !has_mark && section.is_none() {
            return;
        }
        self.out.start(W, "pPr");
        self.paragraph_props_content(props);
        if has_mark {
            self.run_props_element(mark, revisions);
        }
        if let Some(section) = section {
            self.section_props(section);
        }
        self.change("pPrChange", &props.change, |writer, old| {
            writer.out.start(W, "pPr");
            writer.paragraph_props_content(old);
            writer.out.end();
        });
        self.extra(&props.extra);
        self.out.end();
    }

    fn frame(&mut self, frame: &Frame) {
        self.out.start(W, "framePr");
        if let Some(cap) = frame.drop_cap {
            self.out.attr_ns(W, "dropCap", cap.name());
        }
        self.attr_opt("lines", frame.lines);
        self.attr_opt("w", frame.width);
        self.attr_opt("h", frame.height);
        if let Some(rule) = frame.height_rule {
            self.out.attr_ns(W, "hRule", rule.name());
        }
        self.attr_opt("hSpace", frame.horizontal_space);
        self.attr_opt("vSpace", frame.vertical_space);
        if let Some(wrap) = frame.wrap {
            self.out.attr_ns(W, "wrap", wrap.name());
        }
        if let Some(anchor) = frame.vertical_anchor {
            self.out.attr_ns(W, "vAnchor", anchor.name());
        }
        if let Some(anchor) = frame.horizontal_anchor {
            self.out.attr_ns(W, "hAnchor", anchor.name());
        }
        self.attr_opt("x", frame.x);
        if let Some(align) = frame.x_align {
            self.out.attr_ns(W, "xAlign", align.name());
        }
        self.attr_opt("y", frame.y);
        if let Some(align) = frame.y_align {
            self.out.attr_ns(W, "yAlign", align.name());
        }
        self.attr_on("anchorLock", frame.anchor_lock);
        self.out.end();
    }

    pub fn note_props(&mut self, local: &str, props: &NoteProps, separators: &[i32]) {
        self.out.start(W, local);
        self.named("pos", props.position.map(NotePosition::name));
        self.named("numFmt", props.format.map(NumberFormat::name));
        self.int_value("numStart", props.start);
        self.named("numRestart", props.restart.map(NoteRestart::name));
        for &id in separators {
            let name = if local == "footnotePr" {
                "footnote"
            } else {
                "endnote"
            };
            self.out.start(W, name).attr_int(W, "id", id.into()).end();
        }
        self.out.end();
    }

    pub fn section_props(&mut self, props: &SectionProps) {
        self.out.start(W, "sectPr");
        for header in props.headers.as_deref().unwrap_or_default() {
            let Some(id) = self.header_relationship(header) else {
                continue;
            };
            self.out
                .start(
                    W,
                    if header.footer {
                        "footerReference"
                    } else {
                        "headerReference"
                    },
                )
                .attr_ns(W, "type", header.kind.name())
                .attr_ns(Ns::R, "id", &id)
                .end();
        }
        self.section_props_content(props);
        self.change("sectPrChange", &props.change, |writer, old| {
            writer.out.start(W, "sectPr");
            writer.section_props_content(old);
            writer.out.end();
        });
        self.out.end();
    }

    fn section_props_content(&mut self, props: &SectionProps) {
        if let Some(notes) = &props.footnotes {
            self.note_props("footnotePr", notes, &[]);
        }
        if let Some(notes) = &props.endnotes {
            self.note_props("endnotePr", notes, &[]);
        }
        self.named("type", props.start.map(SectionStart::name));
        if let Some(size) = &props.page_size {
            self.out
                .start(W, "pgSz")
                .attr_int(W, "w", size.width.into())
                .attr_int(W, "h", size.height.into());
            if size.landscape {
                self.out.attr_ns(W, "orient", "landscape");
            }
            self.attr_opt("code", size.code);
            self.out.end();
        }
        if let Some(margins) = &props.margins {
            self.out.start(W, "pgMar");
            for (name, value) in [
                ("top", margins.top),
                ("right", margins.right),
                ("bottom", margins.bottom),
                ("left", margins.left),
                ("header", margins.header),
                ("footer", margins.footer),
                ("gutter", margins.gutter),
            ] {
                self.out.attr_int(W, name, value.into());
            }
            self.out.end();
        }
        if let Some((first, other)) = props.paper_source {
            self.out.start(W, "paperSrc");
            self.attr_opt("first", first);
            self.attr_opt("other", other);
            self.out.end();
        }
        if let Some(borders) = &props.borders {
            self.out.start(W, "pgBorders");
            if !borders.in_front {
                self.out.attr_ns(W, "zOrder", "back");
            }
            if borders.display != BorderDisplay::AllPages {
                self.out.attr_ns(W, "display", borders.display.name());
            }
            if borders.offset_from != BorderOffset::Text {
                self.out
                    .attr_ns(W, "offsetFrom", borders.offset_from.name());
            }
            self.border("top", &borders.top);
            self.border("left", &borders.left);
            self.border("bottom", &borders.bottom);
            self.border("right", &borders.right);
            self.out.end();
        }
        if let Some(numbers) = &props.line_numbers {
            self.out
                .start(W, "lnNumType")
                .attr_int(W, "countBy", numbers.every.into());
            if numbers.start != 0 {
                self.out.attr_int(W, "start", numbers.start.into());
            }
            self.attr_opt("distance", numbers.distance);
            self.out.attr_ns(W, "restart", numbers.restart.name()).end();
        }
        if let Some(numbers) = &props.page_numbers {
            self.out.start(W, "pgNumType");
            if let Some(format) = numbers.format {
                self.out.attr_ns(W, "fmt", format.name());
            }
            self.attr_opt("start", numbers.start);
            self.attr_opt("chapStyle", numbers.chapter_style);
            if let Some(separator) = &numbers.chapter_separator {
                self.out.attr_ns(W, "chapSep", separator);
            }
            self.out.end();
        }
        if let Some(columns) = &props.columns {
            self.out.start(W, "cols");
            if columns.count > 1 {
                self.out.attr_int(W, "num", columns.count.into());
            }
            self.attr_on("sep", columns.separator);
            self.out.attr_int(W, "space", columns.space.into());
            if !columns.widths.is_empty() {
                self.out.attr_ns(W, "equalWidth", "0");
            }
            for (width, space) in &columns.widths {
                self.out.start(W, "col").attr_int(W, "w", (*width).into());
                if *space != 0 {
                    self.out.attr_int(W, "space", (*space).into());
                }
                self.out.end();
            }
            self.out.end();
        }
        self.flag("formProt", props.form_protection);
        self.named("vAlign", props.vertical_align.map(VerticalAlign::name));
        self.flag("noEndnote", props.no_endnotes);
        self.flag("titlePg", props.title_page);
        self.named(
            "textDirection",
            props.text_direction.map(TextDirection::name),
        );
        self.flag("bidi", props.right_to_left);
        self.flag("rtlGutter", props.right_gutter);
        if let Some(grid) = &props.grid {
            self.out.start(W, "docGrid");
            if grid.kind != GridKind::Default {
                self.out.attr_ns(W, "type", grid.kind.name());
            }
            if grid.line_pitch != 0 {
                self.out.attr_int(W, "linePitch", grid.line_pitch.into());
            }
            if grid.char_space != 0 {
                self.out.attr_int(W, "charSpace", grid.char_space.into());
            }
            self.out.end();
        }
        self.extra(&props.extra);
    }

    pub fn table_props(&mut self, props: &TableProps) {
        self.table_props_element("tblPr", props);
    }

    fn table_props_element(&mut self, local: &str, props: &TableProps) {
        self.out.start(W, local);
        self.text_value("tblStyle", &props.style);
        if let Some(position) = &props.position {
            self.out.start(W, "tblpPr");
            for (name, value) in [
                ("leftFromText", position.left_space),
                ("rightFromText", position.right_space),
                ("topFromText", position.top_space),
                ("bottomFromText", position.bottom_space),
            ] {
                if value != 0 {
                    self.out.attr_int(W, name, value.into());
                }
            }
            if let Some(anchor) = position.vertical_anchor {
                self.out.attr_ns(W, "vertAnchor", anchor.name());
            }
            if let Some(anchor) = position.horizontal_anchor {
                self.out.attr_ns(W, "horzAnchor", anchor.name());
            }
            if let Some(align) = position.x_align {
                self.out.attr_ns(W, "tblpXSpec", align.name());
            }
            self.attr_opt("tblpX", position.x);
            if let Some(align) = position.y_align {
                self.out.attr_ns(W, "tblpYSpec", align.name());
            }
            self.attr_opt("tblpY", position.y);
            self.out.end();
        }
        if let Some(overlap) = props.overlap {
            self.out
                .val(W, "tblOverlap", if overlap { "overlap" } else { "never" });
        }
        self.flag("bidiVisual", props.right_to_left);
        self.int_value("tblStyleRowBandSize", props.row_band_size);
        self.int_value("tblStyleColBandSize", props.column_band_size);
        self.measure("tblW", props.width);
        self.named("jc", props.justification.map(Justification::name));
        self.measure("tblCellSpacing", props.cell_spacing);
        self.measure("tblInd", props.indent);
        if let Some(borders) = &props.borders {
            self.table_borders("tblBorders", borders);
        }
        self.shading(&props.shading);
        if let Some(layout) = props.layout {
            self.out
                .start(W, "tblLayout")
                .attr_ns(W, "type", layout.name())
                .end();
        }
        if let Some(margins) = &props.cell_margins {
            self.cell_margins("tblCellMar", margins);
        }
        if let Some(look) = &props.look {
            self.table_look(look);
        }
        self.text_value("tblCaption", &props.caption);
        self.text_value("tblDescription", &props.description);
        self.extra(&props.extra);
        let name = if local == "tblPrEx" {
            "tblPrExChange"
        } else {
            "tblPrChange"
        };
        self.change(name, &props.change, |writer, old| {
            writer.table_props_element(local, old)
        });
        self.out.end();
    }

    fn table_borders(&mut self, local: &str, borders: &TableBorders) {
        self.out.start(W, local);
        self.border("top", &borders.top);
        self.border("left", &borders.left);
        self.border("bottom", &borders.bottom);
        self.border("right", &borders.right);
        self.border("insideH", &borders.inside_h);
        self.border("insideV", &borders.inside_v);
        self.border("tl2br", &borders.down);
        self.border("tr2bl", &borders.up);
        self.out.end();
    }

    fn cell_margins(&mut self, local: &str, margins: &CellMargins) {
        self.out.start(W, local);
        for (name, value) in [
            ("top", margins.top),
            ("left", margins.left),
            ("bottom", margins.bottom),
            ("right", margins.right),
        ] {
            self.measure(name, value.map(Measure::Twips));
        }
        self.out.end();
    }

    fn table_look(&mut self, look: &TableLook) {
        let flags = [
            ("firstRow", look.first_row, 0x0020),
            ("lastRow", look.last_row, 0x0040),
            ("firstColumn", look.first_column, 0x0080),
            ("lastColumn", look.last_column, 0x0100),
            ("noHBand", look.no_row_bands, 0x0200),
            ("noVBand", look.no_column_bands, 0x0400),
        ];
        let bits: u16 = flags
            .iter()
            .filter(|(_, on, _)| *on)
            .map(|(_, _, bit)| bit)
            .sum();
        self.out
            .start(W, "tblLook")
            .attr_ns(W, "val", &format!("{bits:04X}"));
        for (name, on, _) in flags {
            self.out.attr_ns(W, name, if on { "1" } else { "0" });
        }
        self.out.end();
    }

    pub fn row_props(&mut self, props: &RowProps) {
        if let Some(exceptions) = &props.exceptions {
            self.table_props_element("tblPrEx", exceptions);
        }
        let plain = RowProps {
            exceptions: None,
            ..props.clone()
        };
        if !plain.is_empty() {
            self.row_props_element(&plain);
        }
    }

    pub fn row_props_element(&mut self, props: &RowProps) {
        self.out.start(W, "trPr");
        self.text_value("cnfStyle", &props.conditional_style);
        self.text_value("divId", &props.div_id);
        self.int_value("gridBefore", props.grid_before);
        self.int_value("gridAfter", props.grid_after);
        self.measure("wBefore", props.width_before);
        self.measure("wAfter", props.width_after);
        self.flag("cantSplit", props.cant_split);
        if let Some(height) = props.height {
            self.out
                .start(W, "trHeight")
                .attr_int(W, "val", height.into());
            if let Some(rule) = props.height_rule {
                self.out.attr_ns(W, "hRule", rule.name());
            }
            self.out.end();
        }
        self.flag("tblHeader", props.header);
        self.measure("tblCellSpacing", props.cell_spacing);
        self.named("jc", props.justification.map(Justification::name));
        self.flag("hidden", props.hidden);
        self.extra(&props.extra);
        for (name, author) in [("ins", &props.inserted), ("del", &props.deleted)] {
            if let Some(author) = author {
                self.start_author(name, author);
                self.out.end();
            }
        }
        self.change("trPrChange", &props.change, |writer, old| {
            writer.row_props_element(old)
        });
        self.out.end();
    }

    pub fn cell_props(&mut self, props: &CellProps) {
        self.out.start(W, "tcPr");
        self.text_value("cnfStyle", &props.conditional_style);
        self.measure("tcW", props.width);
        self.int_value("gridSpan", props.grid_span);
        for (name, merge) in [
            ("hMerge", props.horizontal_merge),
            ("vMerge", props.vertical_merge),
        ] {
            match merge {
                Some(CellMerge::Restart) => {
                    self.out.val(W, name, "restart");
                }
                Some(CellMerge::Continue) => {
                    self.out.empty(W, name);
                }
                None => {}
            }
        }
        if let Some(borders) = &props.borders {
            self.table_borders("tcBorders", borders);
        }
        self.shading(&props.shading);
        self.flag("noWrap", props.no_wrap);
        if let Some(margins) = &props.margins {
            self.cell_margins("tcMar", margins);
        }
        self.named(
            "textDirection",
            props.text_direction.map(TextDirection::name),
        );
        self.flag("tcFitText", props.fit_text);
        self.named("vAlign", props.vertical_align.map(VerticalAlign::name));
        self.flag("hideMark", props.hide_mark);
        self.extra(&props.extra);
        for (name, author) in [("cellIns", &props.inserted), ("cellDel", &props.deleted)] {
            if let Some(author) = author {
                self.start_author(name, author);
                self.out.end();
            }
        }
        self.change("tcPrChange", &props.change, |writer, old| {
            writer.cell_props(old)
        });
        self.out.end();
    }
}
