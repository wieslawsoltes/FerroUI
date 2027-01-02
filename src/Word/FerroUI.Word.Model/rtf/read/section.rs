//! Sections, the settings of the document and what is known about it.

use super::paragraph::{BorderPlace, Side};
use super::Reader;
use crate::content::*;
use crate::dates::DateTime;
use crate::props::*;
use crate::rtf::options::{OPTIONS, PROTECTIONS};
use crate::rtf::words::{self, value_of};
use crate::settings::Protection;
use crate::Str;
use ferroui_openxml::properties::CustomValue;
use std::sync::Arc;

/// The section that is described now, and the page of the document.
#[derive(Debug, Default)]
pub(super) struct Sections {
    pub props: SectionProps,
    pub headers: Vec<HeaderRef>,
    /// The paper and the margins for sections that have none of their own.
    size: Option<PageSize>,
    margins: Option<PageMargins>,
    /// The column whose width comes.
    column: usize,
}

/// The date the words of a group give.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Time {
    parts: [i32; 6],
}

impl Sections {
    pub(super) fn page(&self) -> (PageSize, PageMargins) {
        let letter = SectionProps::letter();
        (
            self.size.unwrap_or_else(|| letter.size()),
            self.margins.unwrap_or(PageMargins {
                left: 1800,
                right: 1800,
                ..letter.page_margins()
            }),
        )
    }

    fn size(&mut self) -> &mut PageSize {
        let usual = self.page().0;
        self.props.page_size.get_or_insert(usual)
    }

    fn margins(&mut self) -> &mut PageMargins {
        let usual = self.page().1;
        self.props.margins.get_or_insert(usual)
    }

    fn page_size(&mut self) -> &mut PageSize {
        let usual = self.page().0;
        self.size.get_or_insert(usual)
    }

    fn page_margins(&mut self) -> &mut PageMargins {
        let usual = self.page().1;
        self.margins.get_or_insert(usual)
    }

    /// The properties of the section that ends now. The next one starts with the same.
    pub(super) fn take(&mut self) -> SectionProps {
        let mut props = self.props.clone();
        let (size, margins) = self.page();
        let mut size = props.page_size.unwrap_or(size);
        // The word for it can be one for the whole document, of which this section is not.
        size.landscape &= size.width >= size.height;
        props.page_size = Some(size);
        props.margins = props.margins.or(Some(margins));
        if let Some(columns) = &mut props.columns {
            if columns.widths.len() != usize::from(columns.count) {
                columns.widths.clear();
            }
        }
        let headers = std::mem::take(&mut self.headers);
        props.headers = (!headers.is_empty()).then_some(headers);
        props
    }
}

impl Reader {
    pub(super) fn page_borders(&mut self) -> &mut PageBorders {
        let borders = self.sections.props.borders.get_or_insert_with(|| {
            Arc::new(PageBorders {
                top: None,
                left: None,
                bottom: None,
                right: None,
                offset_from: BorderOffset::Text,
                display: BorderDisplay::AllPages,
                in_front: true,
            })
        });
        Arc::make_mut(borders)
    }

    pub(super) fn section_word(&mut self, word: &str, value: Option<i32>) -> bool {
        let on = value != Some(0);
        let number = value.unwrap_or(0);
        let twips = number.clamp(-31_680, 31_680);
        let length = number.clamp(1, 31_680);
        if let Some(format) = value_of(words::PAGE_NUMBERS, word) {
            self.page_numbers().format = Some(format);
            return true;
        }
        let sections = &mut self.sections;
        match word {
            "sectd" => {
                sections.props = SectionProps::default();
                sections.column = 0;
                self.page_start = None;
                self.border = BorderPlace::None;
            }
            "sbknone" => sections.props.start = Some(SectionStart::Continuous),
            "sbkcol" => sections.props.start = Some(SectionStart::NextColumn),
            "sbkpage" => sections.props.start = Some(SectionStart::NextPage),
            "sbkeven" => sections.props.start = Some(SectionStart::EvenPage),
            "sbkodd" => sections.props.start = Some(SectionStart::OddPage),
            "pgwsxn" => sections.size().width = length,
            "pghsxn" => sections.size().height = length,
            "lndscpsxn" => sections.size().landscape = on,
            "psz" => sections.page_size().code = Some(number),
            "marglsxn" => sections.margins().left = twips,
            "margrsxn" => sections.margins().right = twips,
            "margtsxn" => sections.margins().top = twips,
            "margbsxn" => sections.margins().bottom = twips,
            "guttersxn" => sections.margins().gutter = twips,
            "headery" => sections.margins().header = twips,
            "footery" => sections.margins().footer = twips,
            "rtlgutter" => sections.props.right_gutter = Some(on),
            "binfsxn" | "binsxn" => {
                let source = sections.props.paper_source.get_or_insert((None, None));
                if word == "binfsxn" {
                    source.0 = Some(number);
                } else {
                    source.1 = Some(number);
                }
            }
            "cols" => {
                sections.props.columns.get_or_insert_default().count = number.clamp(1, 45) as u16;
            }
            "colsx" => sections.props.columns.get_or_insert_default().space = twips,
            "linebetcol" => sections.props.columns.get_or_insert_default().separator = on,
            "colno" => sections.column = usize::try_from(number - 1).unwrap_or(0).min(44),
            "colw" | "colsr" => {
                let column = sections.column;
                let widths = &mut sections.props.columns.get_or_insert_default().widths;
                if widths.len() <= column {
                    widths.resize(column + 1, (0, 0));
                }
                if word == "colw" {
                    widths[column].0 = twips;
                } else {
                    widths[column].1 = twips;
                }
            }
            "titlepg" => sections.props.title_page = Some(on),
            "vertalt" => sections.props.vertical_align = None,
            "vertalc" => sections.props.vertical_align = Some(VerticalAlign::Center),
            "vertalj" => sections.props.vertical_align = Some(VerticalAlign::Both),
            "vertalb" | "vertal" => sections.props.vertical_align = Some(VerticalAlign::Bottom),
            "ltrsect" => sections.props.right_to_left = None,
            "rtlsect" => sections.props.right_to_left = Some(true),
            "stextflow" => {
                sections.props.text_direction = match number {
                    1 => Some(TextDirection::TbRl),
                    2 => Some(TextDirection::BtLr),
                    4 => Some(TextDirection::LrTbV),
                    5 => Some(TextDirection::TbRlV),
                    _ => None,
                };
            }
            "sectunlocked" => sections.props.form_protection = Some(!on),
            "pgnstarts" => self.page_start(number),
            "pgnrestart" => {
                let start = self.page_numbers().start.take().or(self.page_start);
                self.page_numbers().start = start.or(Some(1));
            }
            "pgncont" => self.page_numbers().start = None,
            "pgnhn" => {
                self.page_numbers().chapter_style = (1..=9)
                    .contains(&number)
                    .then_some(number.unsigned_abs() as u8);
            }
            "pgnhnsh" | "pgnhnsp" | "pgnhnsc" | "pgnhnsm" | "pgnhnsn" => {
                let name = match word {
                    "pgnhnsp" => "period",
                    "pgnhnsc" => "colon",
                    "pgnhnsm" => "emDash",
                    "pgnhnsn" => "enDash",
                    _ => "hyphen",
                };
                self.page_numbers().chapter_separator = Some(name.into());
            }
            "linemod" => {
                let lines = self.line_numbers();
                lines.every = number;
            }
            "linex" => {
                self.line_numbers().distance = Some(twips).filter(|twips| *twips > 0);
            }
            "linestarts" => self.line_numbers().start = number,
            "linerestart" => self.line_numbers().restart = LineNumberRestart::NewSection,
            "lineppage" => self.line_numbers().restart = LineNumberRestart::NewPage,
            "linecont" => self.line_numbers().restart = LineNumberRestart::Continuous,
            "sectlinegrid" => self.grid().line_pitch = twips,
            "sectexpand" => self.grid().char_space = number,
            "sectdefaultcl" => self.grid().kind = GridKind::Default,
            "sectspecifyl" => self.grid().kind = GridKind::Lines,
            "sectspecifycl" => self.grid().kind = GridKind::LinesAndChars,
            "sectspecifygen" => self.grid().kind = GridKind::SnapToChars,
            "pgbrdrt" => self.page_side(Side::Top),
            "pgbrdrl" => self.page_side(Side::Left),
            "pgbrdrb" => self.page_side(Side::Bottom),
            "pgbrdrr" => self.page_side(Side::Right),
            "pgbrdropt" => {
                let borders = self.page_borders();
                borders.display = match number & 7 {
                    1 => BorderDisplay::FirstPage,
                    2 => BorderDisplay::NotFirstPage,
                    _ => BorderDisplay::AllPages,
                };
                borders.in_front = number & 8 == 0;
                borders.offset_from = if number >> 5 & 7 == 1 {
                    BorderOffset::Page
                } else {
                    BorderOffset::Text
                };
            }
            _ => return self.note_word(word, number) || self.document_word(word, value),
        }
        true
    }

    fn page_side(&mut self, side: Side) {
        self.border = BorderPlace::Page(side);
        self.edit_border(|border| *border = Border::NONE);
    }

    fn page_start(&mut self, number: i32) {
        self.page_start = Some(number);
        let numbers = self.page_numbers();
        if numbers.start.is_some() {
            numbers.start = Some(number);
        }
    }

    fn page_numbers(&mut self) -> &mut PageNumbers {
        self.sections.props.page_numbers.get_or_insert_default()
    }

    fn line_numbers(&mut self) -> &mut LineNumbers {
        self.sections.props.line_numbers.get_or_insert(LineNumbers {
            every: 1,
            start: 1,
            distance: None,
            restart: LineNumberRestart::NewPage,
        })
    }

    fn grid(&mut self) -> &mut DocGrid {
        self.sections.props.grid.get_or_insert(DocGrid {
            kind: GridKind::Default,
            line_pitch: 360,
            char_space: 0,
        })
    }

    /// How notes are numbered: in the document (`ftn`, `aftn`) or in a section (`sftn`,
    /// `saftn`).
    fn note_word(&mut self, word: &str, number: i32) -> bool {
        let (in_section, rest) = match word.strip_prefix('s') {
            Some(rest) => (true, rest),
            None => (false, word),
        };
        let (endnotes, rest) = match rest.strip_prefix("aftn") {
            Some(rest) => (true, rest),
            None => match rest.strip_prefix("ftn") {
                Some(rest) => (false, rest),
                None => return self.old_note_word(word),
            },
        };
        let props = match (in_section, endnotes) {
            (true, false) => self.sections.props.footnotes.get_or_insert_default(),
            (true, true) => self.sections.props.endnotes.get_or_insert_default(),
            (false, endnotes) => &mut self.notes[usize::from(endnotes)],
        };
        match rest {
            "start" => props.start = Some(number.max(0)),
            "rstcont" => props.restart = Some(NoteRestart::Continuous),
            "restart" => props.restart = Some(NoteRestart::EachSection),
            "rstpg" => props.restart = Some(NoteRestart::EachPage),
            "bj" => props.position = Some(NotePosition::PageBottom),
            "tj" => props.position = Some(NotePosition::BeneathText),
            _ => match value_of(words::NOTE_NUMBERS, rest) {
                Some(format) => props.format = Some(format),
                None => return false,
            },
        }
        true
    }

    fn old_note_word(&mut self, word: &str) -> bool {
        let position = match word {
            "aendnotes" | "endnotes" => NotePosition::SectionEnd,
            "aenddoc" | "enddoc" => NotePosition::DocumentEnd,
            _ => return false,
        };
        self.notes[1].position = Some(position);
        true
    }

    fn document_word(&mut self, word: &str, value: Option<i32>) -> bool {
        let on = value != Some(0);
        let number = value.unwrap_or(0);
        let twips = number.clamp(-31_680, 31_680);
        let sections = &mut self.sections;
        match word {
            "paperw" => sections.page_size().width = number.clamp(1, 31_680),
            "paperh" => sections.page_size().height = number.clamp(1, 31_680),
            "landscape" => sections.page_size().landscape = on,
            "margl" => sections.page_margins().left = twips,
            "margr" => sections.page_margins().right = twips,
            "margt" => sections.page_margins().top = twips,
            "margb" => sections.page_margins().bottom = twips,
            "gutter" => sections.page_margins().gutter = twips,
            "deftab" => {
                let tab = number.clamp(1, 31_680).to_string();
                self.settings().set_value("defaultTabStop", tab);
            }
            "widowctrl" => self.has_widow_control = on,
            "hyphhotz" if number > 0 => {
                self.settings()
                    .set_value("hyphenationZone", twips.to_string());
            }
            "hyphconsec" if number > 0 => {
                let limit = number.min(32_767).to_string();
                self.settings().set_value("consecutiveHyphenLimit", limit);
            }
            "hyphcaps" => self.settings().set_flag("doNotHyphenateCaps", !on),
            "protlevel" => self.protection = PROTECTIONS.get(number.max(0) as usize).copied(),
            "enforceprot" => self.is_unprotected = !on,
            "deff" => {
                self.default_font = Some(number);
                self.reset_formatting();
            }
            "adeff" => self.default_fonts[3] = Some(number),
            "stshfloch" => self.default_fonts[0] = Some(number),
            "stshfhich" => self.default_fonts[1] = Some(number),
            "stshfdbch" => {
                self.default_fonts[2] = Some(number);
                // Only the word processor writes this.
                self.states_all = true;
                self.reset_formatting();
            }
            "stshfbi" => self.default_fonts[3] = Some(number),
            "deflang" => self.default_language = Some(number),
            "ansicpg" => self.encoding = super::CodePage::of_page(number),
            "ansi" => self.encoding = super::CodePage::WESTERN,
            "mac" => self.encoding = super::CodePage::of_page(10_000),
            "pc" => self.encoding = super::CodePage::of_page(437),
            "pca" => self.encoding = super::CodePage::of_page(850),
            _ => {
                if let Some(known) = PROTECTIONS.iter().find(|(_, known)| *known == word) {
                    self.protection = Some(*known);
                    return true;
                }
                let Some(index) = OPTIONS.iter().position(|option| option.word == word) else {
                    return false;
                };
                self.options &= !(1 << index);
                self.options |= u64::from(on) << index;
            }
        }
        true
    }

    pub(super) fn time_word(&mut self, word: &str, number: i32) -> bool {
        let index = match word {
            "yr" => 0,
            "mo" => 1,
            "dy" => 2,
            "hr" => 3,
            "min" => 4,
            "sec" => 5,
            _ => return false,
        };
        self.time.parts[index] = number;
        true
    }

    /// Takes a date of the document.
    pub(super) fn set_time(&mut self, name: &str) {
        let [year, month, day, hour, minute, second] = self.time.parts;
        if !(1601..=9999).contains(&year) {
            return;
        }
        let date = DateTime {
            year,
            month: month.clamp(1, 12) as u8,
            day: day.clamp(1, 31) as u8,
            hour: hour.clamp(0, 23) as u8,
            minute: minute.clamp(0, 59) as u8,
            second: second.clamp(0, 59) as u8,
        };
        let text = Some(format!("{}Z", date_text(date)));
        let core = &mut self.document.core;
        match name {
            "creatim" => core.created = text,
            "revtim" => core.modified = text,
            "printim" => core.last_printed = text,
            _ => {}
        }
    }

    /// Takes a text about the document.
    pub(super) fn set_info(&mut self, name: &str, text: String) {
        let text = text.trim_end_matches('\0').to_owned();
        if text.is_empty() {
            return;
        }
        let core = &mut self.document.core;
        match name {
            "title" => core.title = Some(text),
            "subject" => core.subject = Some(text),
            "author" => core.creator = Some(text),
            "operator" => core.last_modified_by = Some(text),
            "keywords" => core.keywords = Some(text),
            "category" => core.category = Some(text),
            "doccomm" => core.description = Some(text),
            "company" => self.document.extended.set("Company", text.as_str()),
            "manager" => self.document.extended.set("Manager", text.as_str()),
            "hlinkbase" => self.document.extended.set("HyperlinkBase", text.as_str()),
            "propname" => self.property = (text, 30),
            "staticval" => {
                let (name, kind) = self.property.clone();
                let value = match kind {
                    3 => text.trim().parse().ok().map(CustomValue::Integer),
                    5 => text.trim().parse().ok().map(CustomValue::Number),
                    11 => Some(CustomValue::Boolean(text.trim() != "0")),
                    64 => Some(CustomValue::Date(text.clone())),
                    _ => None,
                };
                let value = value.unwrap_or(CustomValue::Text(text));
                self.document.custom.items.push((name, value));
            }
            _ => {}
        }
    }

    /// Gives the section a header or a footer.
    pub(super) fn add_header(&mut self, footer: bool, kind: PageKind, story: StoryId) {
        let headers = &mut self.sections.headers;
        headers.retain(|known| (known.footer, known.kind) != (footer, kind));
        headers.push(HeaderRef {
            footer,
            kind,
            story,
        });
    }

    /// The settings of the document that are known at its end.
    pub(super) fn finish_settings(&mut self) {
        for endnotes in [false, true] {
            let props = self.notes[usize::from(endnotes)];
            if props == NoteProps::default() {
                continue;
            }
            use ferroui_openxml::{Element, Ns};
            let value = |local: &str, value: Str| {
                Element::new(Ns::W, local).with_attr_ns(Ns::W, "val", value)
            };
            let name = if endnotes { "endnotePr" } else { "footnotePr" };
            let mut element = self
                .document
                .settings
                .element(name)
                .cloned()
                .unwrap_or_else(|| Element::new(Ns::W, name));
            let children = [
                props.position.map(|own| value("pos", own.name().into())),
                props.format.map(|own| value("numFmt", own.name().into())),
                props
                    .start
                    .map(|own| value("numStart", own.to_string().into())),
                props
                    .restart
                    .map(|own| value("numRestart", own.name().into())),
            ];
            let children = children.into_iter().flatten();
            let old = std::mem::take(&mut element.children);
            element
                .children
                .extend(children.map(ferroui_openxml::xml::Node::Element));
            element.children.extend(old);
            self.settings().set(name, Some(element));
        }
        self.finish_options();
    }

    fn finish_options(&mut self) {
        use ferroui_openxml::xml::Node;
        use ferroui_openxml::{Element, Ns};
        let mut old = Vec::new();
        for (index, option) in OPTIONS.iter().enumerate() {
            let is_stated = self.options >> index & 1 == 1;
            if is_stated == option.is_off || option.is_off && !self.states_all {
                continue;
            }
            if option.is_old_layout {
                old.push(Node::Element(Element::new(Ns::W, option.setting)));
            } else {
                self.settings().set_flag(option.setting, true);
            }
        }
        if !old.is_empty() {
            let known = self.document.settings.element("compat").cloned();
            let mut compat = known.unwrap_or_else(|| Element::new(Ns::W, "compat"));
            compat.children.splice(0..0, old);
            self.settings().set("compat", Some(compat));
        }
        if let Some((kind, _)) = self.protection.filter(|_| !self.is_unprotected) {
            self.settings().set_protection(&Protection {
                kind: Some(kind),
                enforced: true,
                ..Protection::default()
            });
        }
    }
}

/// A date as documents write it, without a zone.
pub(super) fn date_text(date: DateTime) -> String {
    let DateTime {
        year,
        month,
        day,
        hour,
        minute,
        second,
    } = date;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
}
