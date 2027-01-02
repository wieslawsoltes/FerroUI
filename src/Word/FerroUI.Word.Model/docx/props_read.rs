//! The properties of text, paragraphs, tables and sections from the markup.

use super::read::Context;
use super::W;
use crate::content::{Revision, RevisionKind};
use crate::props::*;
use crate::Str;
use ferroui_openxml::units::{half_points, hex_color, on_off, percent, twips};
use ferroui_openxml::xml::{Reader, Start};
use ferroui_openxml::{Ns, Result};
use smallvec::SmallVec;
use std::sync::Arc;

fn flag(reader: &Reader<'_>) -> Option<bool> {
    Some(on_off(reader.raw_attr("val")))
}

fn text(reader: &Reader<'_>, name: &str) -> Option<Str> {
    reader.attr(name).map(Str::from)
}

fn int<T: TryFrom<i64>>(reader: &Reader<'_>, name: &str) -> Option<T> {
    let raw = reader.raw_attr(name)?.trim();
    let value = raw
        .parse::<i64>()
        .ok()
        .or_else(|| raw.parse::<f64>().ok().map(|value| value.round() as i64))?;
    T::try_from(value).ok()
}

fn length(reader: &Reader<'_>, name: &str) -> Option<i32> {
    twips(reader.raw_attr(name)?)
}

fn theme_part(reader: &Reader<'_>, name: &str) -> Option<u8> {
    u8::from_str_radix(reader.raw_attr(name)?, 16).ok()
}

fn color_of(
    reader: &Reader<'_>,
    value: &str,
    theme: &str,
    tint: &str,
    shade: &str,
) -> Option<Color> {
    let rgb = reader.raw_attr(value).and_then(hex_color);
    if let Some(color) = reader.raw_attr(theme).and_then(ThemeColor::parse) {
        let (tint, shade) = (theme_part(reader, tint), theme_part(reader, shade));
        return Some(Color::Theme {
            color,
            tint,
            shade,
            rgb: rgb.unwrap_or_default(),
        });
    }
    match rgb {
        Some(rgb) => Some(Color::Rgb(rgb)),
        None => reader.raw_attr(value).map(|_| Color::Auto),
    }
}

/// The colour of an element like `w:color`, whose value is in `val`.
pub fn color_value(reader: &Reader<'_>) -> Option<Color> {
    color_of(reader, "val", "themeColor", "themeTint", "themeShade")
}

fn color(reader: &Reader<'_>) -> Option<Color> {
    color_of(reader, "color", "themeColor", "themeTint", "themeShade")
}

pub fn border(reader: &Reader<'_>) -> Option<Border> {
    let name = reader.attr("val")?;
    let kind = BorderKind::parse(&name);
    Some(Border {
        kind: kind.unwrap_or(BorderKind::Single),
        art: kind.is_none().then(|| name.into()),
        size: int(reader, "sz").unwrap_or(0),
        space: int(reader, "space").unwrap_or(0),
        color: color(reader).unwrap_or_default(),
        shadow: reader
            .raw_attr("shadow")
            .is_some_and(|value| on_off(Some(value))),
        frame: reader
            .raw_attr("frame")
            .is_some_and(|value| on_off(Some(value))),
    })
}

fn shading(reader: &Reader<'_>) -> Option<Shading> {
    Some(Shading {
        pattern: reader
            .raw_attr("val")
            .and_then(ShadingPattern::parse)
            .unwrap_or(ShadingPattern::Clear),
        color: color(reader).unwrap_or_default(),
        fill: color_of(
            reader,
            "fill",
            "themeFill",
            "themeFillTint",
            "themeFillShade",
        )
        .unwrap_or_default(),
    })
}

fn font(reader: &Reader<'_>, name: &str, theme: &str) -> Option<FontRef> {
    match reader.raw_attr(theme).and_then(ThemeFont::parse) {
        Some(theme) => Some(FontRef::Theme(theme)),
        None => text(reader, name).map(FontRef::Name),
    }
}

pub fn author(reader: &Reader<'_>) -> Author {
    Author {
        name: text(reader, "author").unwrap_or_default(),
        date: text(reader, "date"),
    }
}

/// The kind of revision an element like `w:ins` stands for.
pub fn revision_kind(local: &str) -> Option<RevisionKind> {
    Some(match local {
        "ins" => RevisionKind::Inserted,
        "del" => RevisionKind::Deleted,
        "moveFrom" => RevisionKind::MovedFrom,
        "moveTo" => RevisionKind::MovedTo,
        _ => return None,
    })
}

/// Reads the element with the properties before a change: the first child `local`.
fn change<P>(
    reader: &mut Reader<'_>,
    local: &str,
    mut read: impl FnMut(&mut Reader<'_>) -> Result<P>,
) -> Result<Option<Arc<PropertyChange<P>>>> {
    let author = author(reader);
    let mut old = None;
    while let Some(start) = reader.next_child()? {
        if start.is(W, local) && old.is_none() {
            old = Some(Arc::new(read(reader)?));
        } else {
            reader.skip_element()?;
        }
    }
    Ok(old.map(|old| Arc::new(PropertyChange { author, old })))
}

/// The text effects of `w14`.
fn is_effect(start: Start<'_>) -> bool {
    start.ns == Ns::W14
        && matches!(
            start.local,
            "glow" | "shadow" | "reflection" | "textOutline" | "textFill" | "scene3d" | "props3d"
        )
}

impl Context<'_> {
    /// Properties of a run, where the reader is at `w:rPr`.
    pub fn run_props(&mut self, reader: &mut Reader<'_>) -> Result<RunProps> {
        self.mark_props(reader, &mut SmallVec::new())
    }

    /// Properties of a paragraph mark, which can be inserted or deleted.
    pub fn mark_props(
        &mut self,
        reader: &mut Reader<'_>,
        revisions: &mut SmallVec<[Arc<Revision>; 1]>,
    ) -> Result<RunProps> {
        let mut props = RunProps::default();
        while let Some(start) = reader.next_child()? {
            if start.ns == W {
                match start.local {
                    "rStyle" => props.style = text(reader, "val"),
                    "rFonts" => {
                        props.font_ascii = font(reader, "ascii", "asciiTheme");
                        props.font_high_ansi = font(reader, "hAnsi", "hAnsiTheme");
                        props.font_east_asia = font(reader, "eastAsia", "eastAsiaTheme");
                        props.font_complex = font(reader, "cs", "cstheme");
                        props.font_hint = reader.raw_attr("hint").and_then(FontHint::parse);
                    }
                    "b" => props.bold = flag(reader),
                    "bCs" => props.bold_complex = flag(reader),
                    "i" => props.italic = flag(reader),
                    "iCs" => props.italic_complex = flag(reader),
                    "caps" => props.caps = flag(reader),
                    "smallCaps" => props.small_caps = flag(reader),
                    "strike" => props.strike = flag(reader),
                    "dstrike" => props.double_strike = flag(reader),
                    "outline" => props.outline = flag(reader),
                    "shadow" => props.shadow = flag(reader),
                    "emboss" => props.emboss = flag(reader),
                    "imprint" => props.imprint = flag(reader),
                    "noProof" => props.no_proof = flag(reader),
                    "snapToGrid" => props.snap_to_grid = flag(reader),
                    "vanish" => props.vanish = flag(reader),
                    "webHidden" => props.web_hidden = flag(reader),
                    "color" => props.color = color_value(reader),
                    "spacing" => props.spacing = length(reader, "val"),
                    "w" => {
                        props.scale = reader
                            .raw_attr("val")
                            .and_then(|value| value.trim_end_matches('%').parse().ok())
                    }
                    "kern" => props.kern = reader.raw_attr("val").and_then(half_points),
                    "position" => props.position = reader.raw_attr("val").and_then(half_points),
                    "sz" => props.size = reader.raw_attr("val").and_then(half_points),
                    "szCs" => props.size_complex = reader.raw_attr("val").and_then(half_points),
                    "highlight" => {
                        props.highlight = reader.raw_attr("val").and_then(Highlight::parse)
                    }
                    "u" => {
                        let kind = reader
                            .raw_attr("val")
                            .map_or(Some(UnderlineKind::Single), UnderlineKind::parse);
                        props.underline = kind.map(|kind| Underline {
                            kind,
                            color: color(reader),
                        });
                    }
                    "effect" => props.effect = text(reader, "val"),
                    "bdr" => props.border = border(reader),
                    "shd" => props.shading = shading(reader),
                    "fitText" => {
                        props.fit_text = length(reader, "val").map(|width| FitText {
                            width,
                            id: int(reader, "id").unwrap_or(0),
                        });
                    }
                    "vertAlign" => {
                        props.vertical = reader.raw_attr("val").and_then(VerticalPosition::parse)
                    }
                    "rtl" => props.right_to_left = flag(reader),
                    "cs" => props.complex = flag(reader),
                    "em" => props.emphasis = reader.raw_attr("val").and_then(Emphasis::parse),
                    "lang" => {
                        props.language = text(reader, "val");
                        props.language_east_asia = text(reader, "eastAsia");
                        props.language_complex = text(reader, "bidi");
                    }
                    "eastAsianLayout" => {
                        let on = |name: &str| {
                            reader
                                .raw_attr(name)
                                .is_some_and(|value| on_off(Some(value)))
                        };
                        props.east_asian_layout = Some(EastAsianLayout {
                            id: int(reader, "id"),
                            combine: on("combine"),
                            combine_brackets: text(reader, "combineBrackets"),
                            vertical: on("vert"),
                            vertical_compress: on("vertCompress"),
                        });
                    }
                    "specVanish" => props.special_vanish = flag(reader),
                    "oMath" => props.math = flag(reader),
                    "rPrChange" => {
                        props.change = change(reader, "rPr", |reader| self.run_props(reader))?;
                        continue;
                    }
                    local => {
                        if let Some(kind) = revision_kind(local) {
                            revisions.push(Arc::new(Revision {
                                kind,
                                author: author(reader),
                            }));
                        } else {
                            props.extra.push(Arc::new(reader.read_element()?));
                            continue;
                        }
                    }
                }
                reader.skip_element()?;
            } else if start.ns == Ns::W14 && !is_effect(start) {
                match start.local {
                    "ligatures" => {
                        props.ligatures = reader.raw_attr("val").and_then(Ligatures::parse)
                    }
                    "numForm" => {
                        props.number_form = reader.raw_attr("val").and_then(NumberForm::parse)
                    }
                    "numSpacing" => {
                        props.number_spacing = reader.raw_attr("val").and_then(NumberSpacing::parse)
                    }
                    "cntxtAlts" => props.contextual_alternates = flag(reader),
                    "stylisticSets" => {
                        let mut sets = Vec::new();
                        while let Some(start) = reader.next_child()? {
                            if start.local == "styleSet" && flag(reader) == Some(true) {
                                sets.extend(int::<u8>(reader, "id"));
                            }
                            reader.skip_element()?;
                        }
                        props.stylistic_sets = Some(sets);
                        continue;
                    }
                    _ => {
                        props.extra.push(Arc::new(reader.read_element()?));
                        continue;
                    }
                }
                reader.skip_element()?;
            } else if is_effect(start) {
                let element = Arc::new(reader.read_element()?);
                props.effects.get_or_insert_with(Vec::new).push(element);
            } else {
                props.extra.push(Arc::new(reader.read_element()?));
            }
        }
        Ok(props)
    }

    /// Properties of a paragraph, where the reader is at `w:pPr`. The properties of its mark and
    /// of the section it ends go into `ends`.
    pub fn paragraph_props(
        &mut self,
        reader: &mut Reader<'_>,
        ends: &mut Ends,
    ) -> Result<ParagraphProps> {
        let mut props = ParagraphProps::default();
        while let Some(start) = reader.next_child()? {
            if start.is(Ns::W15, "collapsed") {
                props.collapsed = flag(reader);
                reader.skip_element()?;
                continue;
            }
            if start.ns != W {
                props.extra.push(Arc::new(reader.read_element()?));
                continue;
            }
            match start.local {
                "pStyle" => props.style = text(reader, "val"),
                "keepNext" => props.keep_next = flag(reader),
                "keepLines" => props.keep_lines = flag(reader),
                "pageBreakBefore" => props.page_break_before = flag(reader),
                "framePr" => props.frame = Some(Arc::new(frame(reader))),
                "widowControl" => props.widow_control = flag(reader),
                "numPr" => {
                    let mut list = ListRef::default();
                    while let Some(start) = reader.next_child()? {
                        match start.local {
                            "numId" => list.list = int(reader, "val"),
                            "ilvl" => list.level = int(reader, "val"),
                            _ => {}
                        }
                        reader.skip_element()?;
                    }
                    props.list = Some(list);
                    continue;
                }
                "suppressLineNumbers" => props.suppress_line_numbers = flag(reader),
                "pBdr" => {
                    let mut borders = ParagraphBorders::default();
                    while let Some(start) = reader.next_child()? {
                        let side = match start.local {
                            "top" => &mut borders.top,
                            "left" | "start" => &mut borders.left,
                            "bottom" => &mut borders.bottom,
                            "right" | "end" => &mut borders.right,
                            "between" => &mut borders.between,
                            _ => &mut borders.bar,
                        };
                        *side = border(reader);
                        reader.skip_element()?;
                    }
                    props.borders = Some(Arc::new(borders));
                    continue;
                }
                "shd" => props.shading = shading(reader),
                "tabs" => {
                    let mut tabs = Vec::new();
                    while let Some(start) = reader.next_child()? {
                        if start.is(W, "tab") {
                            tabs.extend(length(reader, "pos").map(|position| {
                                Tab {
                                    position,
                                    kind: reader
                                        .raw_attr("val")
                                        .and_then(TabKind::parse)
                                        .unwrap_or(TabKind::Start),
                                    leader: reader
                                        .raw_attr("leader")
                                        .and_then(TabLeader::parse)
                                        .unwrap_or(TabLeader::None),
                                }
                            }));
                        }
                        reader.skip_element()?;
                    }
                    tabs.sort_by_key(|tab| tab.position);
                    props.tabs = Some(tabs);
                    continue;
                }
                "suppressAutoHyphens" => props.suppress_hyphens = flag(reader),
                "kinsoku" => props.kinsoku = flag(reader),
                "wordWrap" => props.word_wrap = flag(reader),
                "overflowPunct" => props.overflow_punctuation = flag(reader),
                "topLinePunct" => props.top_line_punctuation = flag(reader),
                "autoSpaceDE" => props.auto_space_letters = flag(reader),
                "autoSpaceDN" => props.auto_space_digits = flag(reader),
                "bidi" => props.right_to_left = flag(reader),
                "adjustRightInd" => props.adjust_right_indent = flag(reader),
                "snapToGrid" => props.snap_to_grid = flag(reader),
                "spacing" => {
                    let auto = |name: &str| reader.raw_attr(name).map(|value| on_off(Some(value)));
                    props.before = length(reader, "before");
                    props.before_lines = int(reader, "beforeLines");
                    props.before_auto = auto("beforeAutospacing");
                    props.after = length(reader, "after");
                    props.after_lines = int(reader, "afterLines");
                    props.after_auto = auto("afterAutospacing");
                    props.line = length(reader, "line");
                    props.line_rule = reader.raw_attr("lineRule").and_then(LineRule::parse);
                }
                "ind" => {
                    let first =
                        |plus: Option<i32>, minus: Option<i32>| minus.map(|value| -value).or(plus);
                    props.indent_start = length(reader, "start").or_else(|| length(reader, "left"));
                    props.indent_start_chars =
                        int(reader, "startChars").or_else(|| int(reader, "leftChars"));
                    props.indent_end = length(reader, "end").or_else(|| length(reader, "right"));
                    props.indent_end_chars =
                        int(reader, "endChars").or_else(|| int(reader, "rightChars"));
                    props.first_line =
                        first(length(reader, "firstLine"), length(reader, "hanging"));
                    props.first_line_chars =
                        first(int(reader, "firstLineChars"), int(reader, "hangingChars"));
                }
                "contextualSpacing" => props.contextual_spacing = flag(reader),
                "mirrorIndents" => props.mirror_indents = flag(reader),
                "suppressOverlap" => props.suppress_overlap = flag(reader),
                "jc" => props.justification = reader.raw_attr("val").and_then(Justification::parse),
                "textDirection" => {
                    props.text_direction = reader.raw_attr("val").and_then(TextDirection::parse)
                }
                "textAlignment" => {
                    props.text_alignment = reader.raw_attr("val").and_then(TextAlignment::parse)
                }
                "textboxTightWrap" => props.textbox_tight_wrap = text(reader, "val"),
                "outlineLvl" => props.outline_level = int(reader, "val"),
                "divId" => props.div_id = text(reader, "val"),
                "cnfStyle" => props.conditional_style = conditional(reader),
                "rPr" => {
                    ends.mark = self.mark_props(reader, &mut ends.revisions)?;
                    continue;
                }
                "sectPr" => {
                    ends.section = Some(self.section_props(reader)?);
                    continue;
                }
                "pPrChange" => {
                    props.change = change(reader, "pPr", |reader| {
                        self.paragraph_props(reader, &mut Ends::default())
                    })?;
                    continue;
                }
                _ => {
                    props.extra.push(Arc::new(reader.read_element()?));
                    continue;
                }
            }
            reader.skip_element()?;
        }
        Ok(props)
    }

    /// Properties of a section, where the reader is at `w:sectPr`.
    pub fn section_props(&mut self, reader: &mut Reader<'_>) -> Result<SectionProps> {
        let mut props = SectionProps::default();
        while let Some(start) = reader.next_child()? {
            if start.ns != W {
                props.extra.push(Arc::new(self.read_element(reader)?));
                continue;
            }
            match start.local {
                "headerReference" | "footerReference" => {
                    let footer = start.local == "footerReference";
                    let kind = reader
                        .raw_attr("type")
                        .and_then(PageKind::parse)
                        .unwrap_or(PageKind::Default);
                    let id = reader.attr_ns(Ns::R, "id").unwrap_or_default();
                    if let Some(story) = self.header_story(&id, footer)? {
                        props.headers.get_or_insert_with(Vec::new).push(HeaderRef {
                            footer,
                            kind,
                            story,
                        });
                    }
                }
                "footnotePr" => {
                    props.footnotes = Some(note_props(reader)?.0);
                    continue;
                }
                "endnotePr" => {
                    props.endnotes = Some(note_props(reader)?.0);
                    continue;
                }
                "type" => props.start = reader.raw_attr("val").and_then(SectionStart::parse),
                "pgSz" => {
                    props.page_size = Some(PageSize {
                        width: length(reader, "w").unwrap_or(12_240),
                        height: length(reader, "h").unwrap_or(15_840),
                        landscape: reader.raw_attr("orient") == Some("landscape"),
                        code: int(reader, "code"),
                    });
                }
                "pgMar" => {
                    let margin = |name: &str, default| length(reader, name).unwrap_or(default);
                    props.margins = Some(PageMargins {
                        top: margin("top", 1440),
                        right: margin("right", 1440),
                        bottom: margin("bottom", 1440),
                        left: margin("left", 1440),
                        header: margin("header", 720),
                        footer: margin("footer", 720),
                        gutter: margin("gutter", 0),
                    });
                }
                "paperSrc" => {
                    props.paper_source = Some((int(reader, "first"), int(reader, "other")))
                }
                "pgBorders" => {
                    let mut borders = PageBorders {
                        top: None,
                        left: None,
                        bottom: None,
                        right: None,
                        offset_from: reader
                            .raw_attr("offsetFrom")
                            .and_then(BorderOffset::parse)
                            .unwrap_or(BorderOffset::Text),
                        display: reader
                            .raw_attr("display")
                            .and_then(BorderDisplay::parse)
                            .unwrap_or(BorderDisplay::AllPages),
                        in_front: reader.raw_attr("zOrder") != Some("back"),
                    };
                    while let Some(start) = reader.next_child()? {
                        let side = match start.local {
                            "top" => &mut borders.top,
                            "left" | "start" => &mut borders.left,
                            "bottom" => &mut borders.bottom,
                            _ => &mut borders.right,
                        };
                        *side = border(reader);
                        reader.skip_element()?;
                    }
                    props.borders = Some(Arc::new(borders));
                    continue;
                }
                "lnNumType" => {
                    props.line_numbers = Some(LineNumbers {
                        every: int(reader, "countBy").unwrap_or(0),
                        start: int(reader, "start").unwrap_or(0),
                        distance: length(reader, "distance"),
                        restart: reader
                            .raw_attr("restart")
                            .and_then(LineNumberRestart::parse)
                            .unwrap_or(LineNumberRestart::NewPage),
                    });
                }
                "pgNumType" => {
                    props.page_numbers = Some(PageNumbers {
                        format: reader.raw_attr("fmt").and_then(NumberFormat::parse),
                        start: int(reader, "start"),
                        chapter_style: int(reader, "chapStyle"),
                        chapter_separator: text(reader, "chapSep"),
                    });
                }
                "cols" => {
                    let equal = on_off(reader.raw_attr("equalWidth").or(Some("1")));
                    let mut columns = Columns {
                        count: int(reader, "num").unwrap_or(1),
                        space: length(reader, "space").unwrap_or(720),
                        separator: reader
                            .raw_attr("sep")
                            .is_some_and(|value| on_off(Some(value))),
                        widths: Vec::new(),
                    };
                    while let Some(start) = reader.next_child()? {
                        if start.is(W, "col") && !equal {
                            columns.widths.push((
                                length(reader, "w").unwrap_or(0),
                                length(reader, "space").unwrap_or(0),
                            ));
                        }
                        reader.skip_element()?;
                    }
                    if !columns.widths.is_empty() {
                        columns.count = columns.widths.len() as u16;
                    }
                    props.columns = Some(columns);
                    continue;
                }
                "formProt" => props.form_protection = flag(reader),
                "vAlign" => {
                    props.vertical_align = reader.raw_attr("val").and_then(VerticalAlign::parse)
                }
                "noEndnote" => props.no_endnotes = flag(reader),
                "titlePg" => props.title_page = flag(reader),
                "textDirection" => {
                    props.text_direction = reader.raw_attr("val").and_then(TextDirection::parse)
                }
                "bidi" => props.right_to_left = flag(reader),
                "rtlGutter" => props.right_gutter = flag(reader),
                "docGrid" => {
                    props.grid = Some(DocGrid {
                        kind: reader
                            .raw_attr("type")
                            .and_then(GridKind::parse)
                            .unwrap_or(GridKind::Default),
                        line_pitch: length(reader, "linePitch").unwrap_or(0),
                        char_space: int(reader, "charSpace").unwrap_or(0),
                    });
                }
                "sectPrChange" => {
                    props.change = change(reader, "sectPr", |reader| self.section_props(reader))?;
                    continue;
                }
                _ => {
                    props.extra.push(Arc::new(self.read_element(reader)?));
                    continue;
                }
            }
            reader.skip_element()?;
        }
        Ok(props)
    }

    pub fn table_props(&mut self, reader: &mut Reader<'_>) -> Result<TableProps> {
        let mut props = TableProps::default();
        while let Some(start) = reader.next_child()? {
            if start.ns != W {
                props.extra.push(Arc::new(reader.read_element()?));
                continue;
            }
            match start.local {
                "tblStyle" => props.style = text(reader, "val"),
                "tblpPr" => props.position = Some(Arc::new(table_position(reader))),
                "tblOverlap" => props.overlap = Some(reader.raw_attr("val") != Some("never")),
                "bidiVisual" => props.right_to_left = flag(reader),
                "tblStyleRowBandSize" => props.row_band_size = int(reader, "val"),
                "tblStyleColBandSize" => props.column_band_size = int(reader, "val"),
                "tblW" => props.width = measure(reader),
                "jc" => props.justification = reader.raw_attr("val").and_then(Justification::parse),
                "tblCellSpacing" => props.cell_spacing = measure(reader),
                "tblInd" => props.indent = measure(reader),
                "tblBorders" => {
                    props.borders = Some(Arc::new(table_borders(reader)?));
                    continue;
                }
                "shd" => props.shading = shading(reader),
                "tblLayout" => props.layout = reader.raw_attr("type").and_then(TableLayout::parse),
                "tblCellMar" => {
                    props.cell_margins = Some(cell_margins(reader)?);
                    continue;
                }
                "tblLook" => props.look = Some(table_look(reader)),
                "tblCaption" => props.caption = text(reader, "val"),
                "tblDescription" => props.description = text(reader, "val"),
                "tblPrChange" => {
                    props.change = change(reader, "tblPr", |reader| self.table_props(reader))?;
                    continue;
                }
                _ => {
                    props.extra.push(Arc::new(reader.read_element()?));
                    continue;
                }
            }
            reader.skip_element()?;
        }
        Ok(props)
    }

    pub fn row_props(&mut self, reader: &mut Reader<'_>) -> Result<RowProps> {
        let mut props = RowProps::default();
        while let Some(start) = reader.next_child()? {
            if start.ns != W {
                props.extra.push(Arc::new(reader.read_element()?));
                continue;
            }
            match start.local {
                "cnfStyle" => props.conditional_style = conditional(reader),
                "divId" => props.div_id = text(reader, "val"),
                "gridBefore" => props.grid_before = int(reader, "val"),
                "gridAfter" => props.grid_after = int(reader, "val"),
                "wBefore" => props.width_before = measure(reader),
                "wAfter" => props.width_after = measure(reader),
                "trHeight" => {
                    props.height = length(reader, "val");
                    props.height_rule = reader.raw_attr("hRule").and_then(LineRule::parse);
                }
                "hidden" => props.hidden = flag(reader),
                "cantSplit" => props.cant_split = flag(reader),
                "tblHeader" => props.header = flag(reader),
                "tblCellSpacing" => props.cell_spacing = measure(reader),
                "jc" => props.justification = reader.raw_attr("val").and_then(Justification::parse),
                "ins" => props.inserted = Some(author(reader)),
                "del" => props.deleted = Some(author(reader)),
                "trPrChange" => {
                    props.change = change(reader, "trPr", |reader| self.row_props(reader))?;
                    continue;
                }
                _ => {
                    props.extra.push(Arc::new(reader.read_element()?));
                    continue;
                }
            }
            reader.skip_element()?;
        }
        Ok(props)
    }

    pub fn cell_props(&mut self, reader: &mut Reader<'_>) -> Result<CellProps> {
        let mut props = CellProps::default();
        while let Some(start) = reader.next_child()? {
            if start.ns != W {
                props.extra.push(Arc::new(reader.read_element()?));
                continue;
            }
            // A merge without a value goes on from the cell before.
            let merge = |reader: &Reader<'_>| {
                Some(
                    reader
                        .raw_attr("val")
                        .and_then(CellMerge::parse)
                        .unwrap_or(CellMerge::Continue),
                )
            };
            match start.local {
                "cnfStyle" => props.conditional_style = conditional(reader),
                "tcW" => props.width = measure(reader),
                "gridSpan" => props.grid_span = int(reader, "val"),
                "hMerge" => props.horizontal_merge = merge(reader),
                "vMerge" => props.vertical_merge = merge(reader),
                "tcBorders" => {
                    props.borders = Some(Arc::new(table_borders(reader)?));
                    continue;
                }
                "shd" => props.shading = shading(reader),
                "noWrap" => props.no_wrap = flag(reader),
                "tcMar" => {
                    props.margins = Some(cell_margins(reader)?);
                    continue;
                }
                "textDirection" => {
                    props.text_direction = reader.raw_attr("val").and_then(TextDirection::parse)
                }
                "tcFitText" => props.fit_text = flag(reader),
                "vAlign" => {
                    props.vertical_align = reader.raw_attr("val").and_then(VerticalAlign::parse)
                }
                "hideMark" => props.hide_mark = flag(reader),
                "cellIns" => props.inserted = Some(author(reader)),
                "cellDel" => props.deleted = Some(author(reader)),
                "tcPrChange" => {
                    props.change = change(reader, "tcPr", |reader| self.cell_props(reader))?;
                    continue;
                }
                _ => {
                    props.extra.push(Arc::new(reader.read_element()?));
                    continue;
                }
            }
            reader.skip_element()?;
        }
        Ok(props)
    }
}

/// What the properties of a paragraph say about its end.
#[derive(Default)]
pub struct Ends {
    pub mark: RunProps,
    pub revisions: SmallVec<[Arc<Revision>; 1]>,
    pub section: Option<SectionProps>,
}

/// Properties of notes, and the identifiers of the separators in the settings.
pub fn note_props(reader: &mut Reader<'_>) -> Result<(NoteProps, Vec<i32>)> {
    let mut props = NoteProps::default();
    let mut separators = Vec::new();
    while let Some(start) = reader.next_child()? {
        match start.local {
            "pos" => props.position = reader.raw_attr("val").and_then(NotePosition::parse),
            "numFmt" => props.format = reader.raw_attr("val").and_then(NumberFormat::parse),
            "numStart" => props.start = int(reader, "val"),
            "numRestart" => props.restart = reader.raw_attr("val").and_then(NoteRestart::parse),
            "footnote" | "endnote" => separators.extend(int::<i32>(reader, "id")),
            _ => {}
        }
        reader.skip_element()?;
    }
    Ok((props, separators))
}

fn frame(reader: &Reader<'_>) -> Frame {
    Frame {
        drop_cap: reader.raw_attr("dropCap").and_then(DropCap::parse),
        lines: int(reader, "lines"),
        width: length(reader, "w"),
        height: length(reader, "h"),
        height_rule: reader.raw_attr("hRule").and_then(LineRule::parse),
        horizontal_space: length(reader, "hSpace"),
        vertical_space: length(reader, "vSpace"),
        wrap: reader.raw_attr("wrap").and_then(FrameWrap::parse),
        horizontal_anchor: reader.raw_attr("hAnchor").and_then(HorizontalAnchor::parse),
        vertical_anchor: reader.raw_attr("vAnchor").and_then(VerticalAnchor::parse),
        x: length(reader, "x"),
        x_align: reader.raw_attr("xAlign").and_then(AnchorAlign::parse),
        y: length(reader, "y"),
        y_align: reader.raw_attr("yAlign").and_then(AnchorAlign::parse),
        anchor_lock: reader
            .raw_attr("anchorLock")
            .is_some_and(|value| on_off(Some(value))),
    }
}

fn table_position(reader: &Reader<'_>) -> TablePosition {
    TablePosition {
        left_space: length(reader, "leftFromText").unwrap_or(0),
        right_space: length(reader, "rightFromText").unwrap_or(0),
        top_space: length(reader, "topFromText").unwrap_or(0),
        bottom_space: length(reader, "bottomFromText").unwrap_or(0),
        horizontal_anchor: reader
            .raw_attr("horzAnchor")
            .and_then(HorizontalAnchor::parse),
        vertical_anchor: reader
            .raw_attr("vertAnchor")
            .and_then(VerticalAnchor::parse),
        x: length(reader, "tblpX"),
        x_align: reader.raw_attr("tblpXSpec").and_then(AnchorAlign::parse),
        y: length(reader, "tblpY"),
        y_align: reader.raw_attr("tblpYSpec").and_then(AnchorAlign::parse),
    }
}

/// A width of a table: twips, or a share. `w:w="50%"` is the Strict form of a share.
fn measure(reader: &Reader<'_>) -> Option<Measure> {
    let raw = reader.raw_attr("w");
    if let Some(share) = raw.filter(|raw| raw.ends_with('%')) {
        return percent(share).map(|thousandths| Measure::Percent(thousandths / 20));
    }
    Some(match reader.raw_attr("type").unwrap_or("dxa") {
        "auto" => Measure::Auto,
        "nil" => Measure::Nil,
        "pct" => Measure::Percent(raw.and_then(|raw| raw.parse().ok()).unwrap_or(0)),
        _ => Measure::Twips(raw.and_then(twips).unwrap_or(0)),
    })
}

fn table_borders(reader: &mut Reader<'_>) -> Result<TableBorders> {
    let mut borders = TableBorders::default();
    while let Some(start) = reader.next_child()? {
        let side = match start.local {
            "top" => &mut borders.top,
            "left" | "start" => &mut borders.left,
            "bottom" => &mut borders.bottom,
            "right" | "end" => &mut borders.right,
            "insideH" => &mut borders.inside_h,
            "insideV" => &mut borders.inside_v,
            "tl2br" => &mut borders.down,
            "tr2bl" => &mut borders.up,
            _ => {
                reader.skip_element()?;
                continue;
            }
        };
        *side = border(reader);
        reader.skip_element()?;
    }
    Ok(borders)
}

fn cell_margins(reader: &mut Reader<'_>) -> Result<CellMargins> {
    let mut margins = CellMargins::default();
    while let Some(start) = reader.next_child()? {
        let side = match start.local {
            "top" => &mut margins.top,
            "left" | "start" => &mut margins.left,
            "bottom" => &mut margins.bottom,
            _ => &mut margins.right,
        };
        *side = measure(reader).and_then(Measure::twips);
        reader.skip_element()?;
    }
    Ok(margins)
}

/// The look as attributes, or as the bits older files have.
fn table_look(reader: &Reader<'_>) -> TableLook {
    let bits = reader
        .raw_attr("val")
        .and_then(|value| u16::from_str_radix(value, 16).ok())
        .unwrap_or(0);
    let on = |name: &str, bit: u16| {
        reader
            .raw_attr(name)
            .map_or(bits & bit != 0, |value| on_off(Some(value)))
    };
    TableLook {
        first_row: on("firstRow", 0x0020),
        last_row: on("lastRow", 0x0040),
        first_column: on("firstColumn", 0x0080),
        last_column: on("lastColumn", 0x0100),
        no_row_bands: on("noHBand", 0x0200),
        no_column_bands: on("noVBand", 0x0400),
    }
}

/// The parts of a table style that apply, as twelve digits.
fn conditional(reader: &Reader<'_>) -> Option<Str> {
    if let Some(bits) = text(reader, "val") {
        return Some(bits);
    }
    const NAMES: [&str; 12] = [
        "firstRow",
        "lastRow",
        "firstColumn",
        "lastColumn",
        "oddVBand",
        "evenVBand",
        "oddHBand",
        "evenHBand",
        // In the order of the digits, each row goes from its end to its start.
        "firstRowLastColumn",
        "firstRowFirstColumn",
        "lastRowLastColumn",
        "lastRowFirstColumn",
    ];
    let bits: String = NAMES
        .iter()
        .map(|name| {
            if reader
                .raw_attr(name)
                .is_some_and(|value| on_off(Some(value)))
            {
                '1'
            } else {
                '0'
            }
        })
        .collect();
    Some(bits.into())
}
