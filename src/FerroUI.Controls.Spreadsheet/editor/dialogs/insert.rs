//! Questions about what is put into a worksheet: links, sparklines and the text of a shape.

use super::super::SpreadsheetEditor;
use super::Question;
use crate::charts::object_of;
use crate::forms::{index_of, text_of, Form};
use ferroui_drawingml::text::TextBody;
use ferroui_spreadsheet_core::address::RangeRef;
use ferroui_spreadsheet_core::drawing::{DrawingContent, SparklineGroup, SparklineKind};
use ferroui_spreadsheet_core::edit::Entry;
use ferroui_spreadsheet_core::worksheet::Hyperlink;
use ferroui_spreadsheet_core::Color;
use std::sync::Arc;

const LINES: [(&str, SparklineKind); 3] =
    [("Line", SparklineKind::Line), ("Column", SparklineKind::Column), ("Win/Loss", SparklineKind::WinLoss)];

impl SpreadsheetEditor {
    /// Asks where a click on the selected cells leads to.
    pub fn show_link(&self) -> bool {
        let Some((session, sheet, ranges)) = self.target() else {
            return false;
        };
        let Some(range) = ranges.last().copied() else {
            return false;
        };
        let active = session.active_cell();
        let known =
            session.read_sheet(|_, sheet| sheet.hyperlinks.iter().find(|link| link.range.contains(active)).cloned()).flatten();
        let shown = session.read_workbook(|workbook| workbook.shown_text(sheet, active));
        let form = Form::new();
        let is_inside = known.as_ref().is_some_and(|link| link.target.is_none());
        let kind = form.radio(&["Web page, file or e-mail address", "Place in this workbook"], usize::from(is_inside));
        let text = form.text("Text to display", &shown);
        let address = form.text("Address", known.as_ref().and_then(|link| link.target.as_deref()).unwrap_or_default());
        let place = form.text("Cell or name", known.as_ref().and_then(|link| link.location.as_deref()).unwrap_or("A1"));
        let tip = form.text("ScreenTip", known.as_ref().and_then(|link| link.tooltip.as_deref()).unwrap_or_default());
        let rows = [super::parent_row(&address), super::parent_row(&place)];
        let show = move |kind: usize| {
            rows[0].set_is_visible(kind == 0);
            rows[1].set_is_visible(kind == 1);
        };
        show(usize::from(is_inside));
        kind.changed(show);
        let first = if is_inside { place.clone() } else { address.clone() };
        let title = if known.is_some() { "Edit Link" } else { "Insert Link" };
        let is_there = known.is_some();
        let range = known.as_ref().map_or(range, |link| link.range);
        let mut question = Question::new(title, form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let (target, location) = if kind.index() == 0 {
                let address = completed_address(&text_of(&address));
                if address.is_empty() {
                    this.tell(title, "Enter an address.");
                    return false;
                }
                (Some(address.as_str().into()), None)
            } else {
                let place = text_of(&place);
                if session.range_named(&place).is_none() {
                    this.tell(title, "The reference is not valid.");
                    return false;
                }
                (None, Some(place.trim().into()))
            };
            let text = text_of(&text);
            let tooltip = text_of(&tip);
            let link = Hyperlink {
                range,
                target,
                location,
                tooltip: (!tooltip.is_empty()).then(|| tooltip.into()),
                display: (!text.is_empty()).then(|| text.as_str().into()),
            };
            let new_text = if text.is_empty() && shown.is_empty() {
                // A cell without a text shows where its link leads to.
                link.target.as_deref().or(link.location.as_deref()).map(str::to_owned)
            } else {
                (text != shown).then_some(text)
            };
            session
                .edit(title, Some(crate::grid::rows_of(&[range])), |workbook| {
                    if let Some(text) = new_text {
                        let cell = RangeRef::cell(range.start);
                        workbook.enter(sheet, &[cell], range.start, Entry { text: &text, now: crate::session::now() })?;
                    }
                    workbook.set_hyperlink(sheet, link)
                })
                .is_some()
        });
        if is_there {
            question = question.answer("Remove Link", |this| {
                this.edit("Remove Link", true, |workbook, sheet, ranges| workbook.remove_hyperlinks(sheet, ranges))
            });
        }
        self.ask(question)
    }

    /// Asks for the data of sparklines and for the cells that they are in.
    pub fn show_sparklines(&self) -> bool {
        let Some((session, sheet, ranges)) = self.target() else {
            return false;
        };
        let Some(range) = ranges.last().copied() else {
            return false;
        };
        let has_data = session.read_workbook(|workbook| !workbook.is_empty_range(sheet, range));
        let text = session.reference_text(Some(sheet), range);
        let form = self.picking_form();
        let kind = form.radio(&LINES.map(|(name, _)| name), 0);
        let data = form.range("Data range", if has_data { &text } else { "" });
        let place = form.range("Location range", if has_data { "" } else { &text });
        let first = if has_data { place.clone() } else { data.clone() };
        self.ask(Question::new("Create Sparklines", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let source = session.range_named(&text_of(&data));
            let target = session.range_named(&text_of(&place)).filter(|(place, _)| *place == sheet);
            let (Some(source), Some((_, target))) = (source, target) else {
                this.tell("Create Sparklines", "The location or data range reference is not valid.");
                return false;
            };
            let group = SparklineGroup {
                kind: LINES[kind.index()].1,
                color: Color::theme(4, 0.0),
                negative_color: Color::theme(5, 0.0),
                ..SparklineGroup::default()
            };
            session.edit("Insert Sparklines", None, |workbook| workbook.set_sparklines(sheet, target, source, group)).is_some()
        }))
    }

    /// Asks for the text of the selected shape.
    pub fn show_drawing_text(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let [id] = self.grid().selected_drawings()[..] else {
            return false;
        };
        if let Some(part) = self.grid().chart_part() {
            return self.show_part_text(part);
        }
        if self.grid().selected_diagram().is_some() {
            return self.write_in_diagram();
        }
        let sheet = session.active_sheet();
        let object = session
            .read_sheet(|_, sheet| sheet.drawings.iter().find(|drawing| drawing.id == id).and_then(object_of).cloned())
            .flatten();
        let Some(object) = object else { return false };
        let Some(body) = object.text() else {
            return false;
        };
        let form = Form::new();
        let input = form.lines("", &body.text().replace('\u{B}', "\n"), 120.0);
        let sides = ["Left", "Center", "Right", "Justify"];
        let now = body.paragraphs.first().and_then(|paragraph| paragraph.properties.alignment);
        let alignment = form.choice("Alignment", &sides, now.map_or(0, side_of));
        let old = text_of(&input);
        let first = input.clone();
        self.ask(Question::new("Edit Text", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let text = text_of(&input);
            let mut new = if text == old { body.clone() } else { with_lines(&body, &text) };
            let side = index_of(&alignment);
            if side != now.map_or(0, side_of) {
                for paragraph in &mut new.paragraphs {
                    let paragraph = Arc::make_mut(paragraph);
                    Arc::make_mut(&mut paragraph.properties).alignment = Some(SIDES[side]);
                }
            }
            let object: Arc<ferroui_spreadsheet_xlsx::DrawingObject> = Arc::new(object.with_text(&new));
            session
                .edit("Edit Text", None, |workbook| {
                    workbook.change_drawings(sheet, &[id], |drawing| drawing.content = DrawingContent::Other(object.clone()))
                })
                .is_some()
        }))
    }

    /// Asks for the text of a title of the selected chart.
    fn show_part_text(&self, part: ferroui_openxml_charts::Part) -> bool {
        let [id] = self.grid().selected_drawings()[..] else {
            return false;
        };
        let Some(text) = self.grid().painted_chart(id).and_then(|chart| chart.space.title_text(part)) else {
            return false;
        };
        let form = Form::new();
        let input = form.lines("", &text.replace('\u{B}', "\n"), 80.0);
        let first = input.clone();
        self.ask(Question::new("Edit Text", form).first(&first).answer("OK", move |this| {
            let text = text_of(&input);
            this.change_chart("Edit Text", |chart| {
                chart.set_title_text(part, &text);
            });
            true
        }))
    }
}

use ferroui_drawingml::text::TextAlignment;
const SIDES: [TextAlignment; 4] = [TextAlignment::Left, TextAlignment::Center, TextAlignment::Right, TextAlignment::Justify];

fn side_of(alignment: TextAlignment) -> usize {
    SIDES.iter().position(|side| *side == alignment).unwrap_or(0)
}

/// A text with other lines, each with the formats of the paragraph that was there.
fn with_lines(body: &TextBody, text: &str) -> TextBody {
    let mut new = TextBody { properties: body.properties.clone(), list_style: body.list_style.clone(), ..TextBody::new(text) };
    for (index, paragraph) in new.paragraphs.iter_mut().enumerate() {
        let Some(old) = body.paragraphs.get(index).or(body.paragraphs.last()) else {
            continue;
        };
        let paragraph = Arc::make_mut(paragraph);
        paragraph.properties = old.properties.clone();
        if let Some(format) = old.runs.first().map(|run| run.properties.clone()) {
            paragraph.runs.iter_mut().for_each(|run| run.properties = format.clone());
        }
        paragraph.end = old.end.clone();
    }
    new
}

/// An address with the scheme that it needs: `www.site.org` is a web page and `name@site.org` an
/// e-mail address.
fn completed_address(text: &str) -> String {
    let text = text.trim();
    let has_scheme = text.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1 && scheme.chars().all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '+' | '-' | '.'))
    });
    if text.is_empty() || has_scheme {
        return text.to_owned();
    }
    if text.starts_with("www.") {
        return format!("https://{text}");
    }
    if text.contains('@') && !text.contains(['/', '\\', ' ']) {
        return format!("mailto:{text}");
    }
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_get_their_scheme() {
        let known = [
            ("www.site.org/a", "https://www.site.org/a"),
            ("ann@site.org", "mailto:ann@site.org"),
            ("http://a", "http://a"),
            ("C:\\data\\a.xlsx", "C:\\data\\a.xlsx"),
            ("../report.xlsx", "../report.xlsx"),
        ];
        for (text, address) in known {
            assert_eq!(completed_address(text), address);
        }
    }

    #[test]
    fn new_lines_keep_the_formats() {
        let body = TextBody::new("one\ntwo");
        assert_eq!(with_lines(&body, "a\nb\nc").text(), "a\nb\nc");
        assert_eq!(with_lines(&body, "").text(), "");
    }
}
