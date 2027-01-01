//! The shared strings part, and texts with several fonts.

use crate::styles::{read_font, write_font};
use crate::text::{decode_text, encode_text, Build};
use ferroui_openxml::xml::{decode, Node, Reader, Writer};
use ferroui_openxml::{Element, Ns, Result};
use ferroui_spreadsheet_core::style::Font;
use ferroui_spreadsheet_core::worksheet::RichText;
use ferroui_spreadsheet_core::{CellRef, RangeRef, TextRun, ValueView, Workbook};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

/// The strings of a file in their order.
#[derive(Clone, Debug, Default)]
pub(crate) struct SharedStrings {
    pub items: Vec<RichText>,
    /// The markup of items with more than text and fonts: how a text is pronounced.
    extras: FxHashMap<u32, Element>,
}

impl SharedStrings {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let text = decode(bytes)?;
        let mut reader = Reader::new(&text);
        reader.root()?;
        let mut strings = Self::default();
        let mut fonts = FontCache::default();
        while let Some(item) = reader.next_child()? {
            if item.local != "si" {
                reader.skip_element()?;
                continue;
            }
            let number = strings.items.len() as u32;
            let (text, extra) = read_item(&mut reader, &mut fonts)?;
            strings.items.push(text);
            if let Some(extra) = extra {
                strings.extras.insert(number, extra);
            }
        }
        Ok(strings)
    }
}

/// Runs of a file often have the same few fonts.
#[derive(Default)]
struct FontCache(FxHashMap<Font, Arc<Font>>);

impl FontCache {
    fn get(&mut self, font: Font) -> Arc<Font> {
        self.0.entry(font).or_insert_with_key(|font| Arc::new(font.clone())).clone()
    }
}

/// An `si`, most often with one `t` only, which needs no tree.
fn read_item(reader: &mut Reader, fonts: &mut FontCache) -> Result<(RichText, Option<Element>)> {
    let mut plain: Option<Arc<str>> = None;
    let mut rest: Option<Element> = None;
    while let Some(child) = reader.next_child()? {
        if child.local == "t" && rest.is_none() && plain.is_none() {
            let text = reader.text_content()?;
            plain = Some(decode_text(&text).as_ref().into());
        } else {
            let first = plain.as_deref().map(|text| Element::x("t").with_text(encode_text(text)));
            rest.get_or_insert_with(|| {
                let mut item = Element::x("si");
                item.children.extend(first.map(Node::Element));
                item
            })
            .push(reader.read_element()?);
        }
    }
    let Some(element) = rest else {
        return Ok((RichText { text: plain.unwrap_or_else(|| "".into()), runs: None }, None));
    };
    let has_extras = element.elements().any(|child| !matches!(&*child.local, "t" | "r"));
    Ok((read_rich_text_with(&element, fonts), has_extras.then_some(element)))
}

/// The text of an `si`, an `is` or a `text`.
pub(crate) fn read_rich_text(element: &Element) -> RichText {
    read_rich_text_with(element, &mut FontCache::default())
}

fn read_rich_text_with(element: &Element, fonts: &mut FontCache) -> RichText {
    let mut text = String::new();
    let mut runs: Vec<TextRun> = Vec::new();
    for child in element.elements() {
        let (part, font) = match &*child.local {
            "t" => (child.text(), None),
            "r" => {
                let part = child.child_local("t").map(Element::text).unwrap_or_default();
                (part, child.child_local("rPr").map(|properties| fonts.get(read_font(properties))))
            }
            _ => continue,
        };
        let part = decode_text(&part);
        if part.is_empty() {
            continue;
        }
        text.push_str(&part);
        match runs.last_mut() {
            Some(last) if last.font == font => last.length += part.len() as u32,
            _ => runs.push(TextRun { length: part.len() as u32, font }),
        }
    }
    let has_fonts = runs.iter().any(|run| run.font.is_some());
    RichText { text: text.into(), runs: has_fonts.then(|| runs.into()) }
}

fn needs_space_attribute(text: &str) -> bool {
    let is_space = |character: Option<char>| character.is_some_and(|character| character.is_ascii_whitespace());
    is_space(text.chars().next()) || is_space(text.chars().next_back()) || text.contains('\n')
}

fn write_text(writer: &mut Writer, text: &str) {
    writer.start(Ns::X, "t");
    if needs_space_attribute(text) {
        writer.attr_ns(Ns::XML, "space", "preserve");
    }
    writer.text(&encode_text(text)).end();
}

/// Writes the content of an `si`, an `is` or a `text`.
pub(crate) fn write_rich_text(writer: &mut Writer, text: &str, runs: Option<&[TextRun]>) {
    let Some(runs) = runs else { return write_text(writer, text) };
    let mut rest = text;
    for run in runs {
        let length = (run.length as usize).min(rest.len());
        let Some((part, after)) = rest.split_at_checked(length) else { break };
        rest = after;
        writer.start(Ns::X, "r");
        if let Some(font) = &run.font {
            writer.element(&write_font(font, "rPr", "rFont"));
        }
        write_text(writer, part);
        writer.end();
    }
    if !rest.is_empty() {
        writer.start(Ns::X, "r");
        write_text(writer, rest);
        writer.end();
    }
}

/// Where a text and its runs are in memory: cells with one text of the table share both.
type Place = (usize, usize);

fn place(text: &Arc<str>, runs: Option<&Arc<[TextRun]>>) -> Place {
    (Arc::as_ptr(text).cast::<u8>() as usize, runs.map_or(0, |runs| Arc::as_ptr(runs).cast::<u8>() as usize))
}

/// The numbers of the texts in the table that is written.
pub(crate) struct StringNumbers {
    by_place: FxHashMap<Place, u32>,
}

impl StringNumbers {
    pub fn get(&self, text: &Arc<str>, runs: Option<&Arc<[TextRun]>>) -> u32 {
        self.by_place.get(&place(text, runs)).copied().unwrap_or(0)
    }
}

type Entry<'a> = (&'a Arc<str>, Option<&'a Arc<[TextRun]>>);
type Key<'a> = (&'a str, Option<&'a [TextRun]>);

/// Collects the texts of the workbook and writes the table. The strings that the file had keep their
/// numbers, because worksheets that did not change are not written again; those that no cell has any
/// more are emptied, so that a deleted text is not left in the file.
pub(crate) fn write_strings(workbook: &Workbook, source: &SharedStrings) -> (Vec<u8>, StringNumbers) {
    let mut by_place: FxHashMap<Place, u32> = FxHashMap::default();
    for (number, item) in source.items.iter().enumerate() {
        by_place.entry(place(&item.text, item.runs.as_ref())).or_insert(number as u32);
    }
    // By its text, which is only needed for texts that are not from the file.
    let mut by_text: Option<FxHashMap<Key, u32>> = None;
    let index = || {
        let items = source.items.iter().enumerate().rev();
        items.map(|(number, item)| ((&*item.text, item.runs.as_deref()), number as u32)).collect()
    };
    let mut used: FxHashSet<u32> = FxHashSet::default();
    let mut added: Vec<Entry> = Vec::new();
    let mut count = 0u64;
    // The cells next to each other often have the same text.
    let mut last = (0, 0);
    for sheet in workbook.sheets() {
        sheet.cells.for_each_text(RangeRef::ALL, |_: CellRef, text, runs, has_formula| {
            if has_formula {
                return;
            }
            count += 1;
            let at = place(text, runs);
            if at == last {
                return;
            }
            last = at;
            let number = *by_place.entry(at).or_insert_with(|| {
                *by_text.get_or_insert_with(index).entry((text, runs.map(|runs| &**runs))).or_insert_with(|| {
                    added.push((text, runs));
                    (source.items.len() + added.len() - 1) as u32
                })
            });
            used.insert(number);
        });
    }
    let mut writer = Writer::part();
    writer.start_with(Ns::X, "sst", &[(ferroui_openxml::SmallStr::EMPTY, Ns::X)]);
    writer.attr("count", &count.to_string());
    writer.attr("uniqueCount", &(source.items.len() + added.len()).to_string());
    for (number, item) in source.items.iter().enumerate() {
        let number = number as u32;
        match source.extras.get(&number) {
            Some(extra) if used.contains(&number) => {
                writer.element(extra);
            }
            _ => {
                writer.start(Ns::X, "si");
                if used.contains(&number) {
                    write_rich_text(&mut writer, &item.text, item.runs.as_deref());
                } else {
                    write_text(&mut writer, "");
                }
                writer.end();
            }
        }
    }
    for (text, runs) in added {
        writer.start(Ns::X, "si");
        write_rich_text(&mut writer, text, runs.map(|runs| &**runs));
        writer.end();
    }
    writer.end();
    (writer.finish(), StringNumbers { by_place })
}

/// Whether a value is a constant text, which is in the table.
pub(crate) const fn is_shared(value: &ValueView<'_>, has_formula: bool) -> bool {
    matches!(value, ValueView::Text(_)) && !has_formula
}

/// The text of the element just started, with the escapes of SpreadsheetML resolved.
pub(crate) fn element_text(reader: &mut Reader) -> Result<Arc<str>> {
    let text = reader.text_content()?;
    Ok(decode_text(&text).as_ref().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(items: &str) -> SharedStrings {
        let text = format!(r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{items}</sst>"#);
        SharedStrings::read(text.as_bytes()).unwrap()
    }

    #[test]
    fn runs_cover_the_text() {
        let strings = read(
            "<si><t>plain</t></si><si><r><t xml:space=\"preserve\">a </t></r><r><rPr><b/><sz val=\"12\"/><rFont val=\"Arial\"/></rPr><t>bé</t></r></si><si/>",
        );
        assert_eq!(&*strings.items[0].text, "plain");
        assert_eq!(strings.items[0].runs, None);
        let rich = &strings.items[1];
        assert_eq!(&*rich.text, "a bé");
        let runs = rich.runs.as_ref().unwrap();
        assert_eq!(runs.iter().map(|run| run.length).collect::<Vec<_>>(), [2, 3]);
        assert!(runs[0].font.is_none());
        let font = runs[1].font.as_ref().unwrap();
        assert!(font.bold && &*font.name == "Arial" && font.size.0 == 12.0);
        assert_eq!(&*strings.items[2].text, "");
    }

    #[test]
    fn deleted_texts_leave_the_file_and_numbers_stay() {
        let source = read("<si><t>secret</t></si><si><t>kept</t><rPh sb=\"0\" eb=\"1\"><t>kana</t></rPh></si>");
        let mut workbook = Workbook::default();
        let sheet = workbook.active_sheet;
        let cells = &mut workbook.sheet_mut(sheet).unwrap().cells;
        let kept = source.items[1].text.clone();
        cells.set_value(CellRef::new(0, 0), &ferroui_spreadsheet_core::CellValue::Text(kept.clone()));
        let new: Arc<str> = "new".into();
        cells.set_value(CellRef::new(1, 0), &ferroui_spreadsheet_core::CellValue::Text(new.clone()));
        let (part, numbers) = write_strings(&workbook, &source);
        assert_eq!((numbers.get(&kept, None), numbers.get(&new, None)), (1, 2));
        let text = String::from_utf8(part.clone()).unwrap();
        assert!(!text.contains("secret") && text.contains("kana"), "{text}");
        let again = SharedStrings::read(&part).unwrap();
        assert_eq!(again.items.iter().map(|item| &*item.text).collect::<Vec<_>>(), ["", "kept", "new"]);
    }
}
