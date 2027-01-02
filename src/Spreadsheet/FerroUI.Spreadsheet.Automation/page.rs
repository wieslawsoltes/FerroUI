//! How worksheets are printed: `PageSetup` and page breaks.

use crate::format::{number_of, of_number};
use crate::range::range_argument;
use crate::sheets::{SheetObject, SheetPlace};
use crate::{listed, place_of};
use ferroui_spreadsheet_core::page::{HeaderFooter, PageSetup as Page, PrintComments, PrintErrors};
use ferroui_spreadsheet_core::workbook::{PRINT_AREA, PRINT_TITLES};
use ferroui_spreadsheet_core::{CellRef, RangeRef};
use ferroui_visualbasic_runtime::{Call, CallKind, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};

/// `Worksheet.PageSetup`
pub(crate) struct PageSetup(pub SheetPlace);

impl HostObject for PageSetup {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PageSetup")
    }
}

const POINTS: f64 = 72.0;
const MANUAL_BREAK: i32 = -4135;

pub(crate) const ERRORS: [(PrintErrors, i32); 4] =
    [(PrintErrors::Displayed, 0), (PrintErrors::Blank, 1), (PrintErrors::Dash, 2), (PrintErrors::NotAvailable, 3)];
pub(crate) const COMMENTS: [(PrintComments, i32); 3] =
    [(PrintComments::None, -4142), (PrintComments::AtEnd, 1), (PrintComments::AsDisplayed, 16)];

impl PageSetup {
    fn read<T>(&self, read: impl FnOnce(&Page) -> T) -> Outcome<T> {
        self.0.read(|_, sheet| read(&sheet.page))
    }

    fn change(&self, change: impl FnOnce(&mut Page)) -> Outcome<()> {
        self.0.excel.write(&self.0.book, |workbook| workbook.change_page(self.0.id, change))
    }

    /// The address of the cells that a name of the worksheet has, without its name.
    fn ranges(&self, name: &str) -> Outcome<Vec<RangeRef>> {
        let environment = crate::reference::environment_of(&self.0.excel, &self.0.book)?;
        self.0.excel.read(&self.0.book, |workbook| workbook.ranges_of_name(&environment, self.0.id, name))
    }

    fn set_ranges(&self, name: &str, ranges: &[RangeRef]) -> Outcome<()> {
        self.0.excel.change(&self.0.book, |workbook| workbook.set_sheet_name(self.0.id, name, ranges))
    }

    /// The rows or the columns that each page repeats.
    fn title(&self, is_rows: bool) -> Outcome {
        let fits = |range: &&RangeRef| if is_rows { range.is_whole_rows() } else { range.is_whole_columns() };
        let ranges = self.ranges(PRINT_TITLES)?;
        Ok(Value::text(
            ranges.iter().find(fits).map(|range| crate::reference::address_of(&[*range], Default::default())).unwrap_or_default(),
        ))
    }

    fn set_title(&self, call: &mut Call<'_>, is_rows: bool) -> Outcome<()> {
        let text = call.string(0)?;
        let mut ranges = self.ranges(PRINT_TITLES)?;
        ranges.retain(|range| if is_rows { !range.is_whole_rows() } else { !range.is_whole_columns() });
        if !text.trim().is_empty() {
            let range = range_argument(call, 0, &self.0.excel)?.only()?;
            let whole = if is_rows {
                RangeRef::rows(range.start.row, range.end.row)
            } else {
                RangeRef::columns(range.start.column, range.end.column)
            };
            ranges.push(whole);
        }
        self.set_ranges(PRINT_TITLES, &ranges)
    }
}

/// Which texts of the headers and footers.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pages {
    Odd,
    Even,
    First,
}

/// The left, the middle and the right part of a header.
pub(crate) fn parts(text: &str) -> [String; 3] {
    let mut parts = [String::new(), String::new(), String::new()];
    // Without a code the text is in the middle.
    let (mut part, mut signs) = (1, text.chars().peekable());
    while let Some(sign) = signs.next() {
        if sign != '&' {
            parts[part].push(sign);
            continue;
        }
        match signs.next() {
            Some('L' | 'l') => part = 0,
            Some('C' | 'c') => part = 1,
            Some('R' | 'r') => part = 2,
            Some(code) => parts[part].extend(['&', code]),
            None => {}
        }
    }
    parts
}

fn joined(parts: &[String; 3]) -> String {
    ["&L", "&C", "&R"]
        .iter()
        .zip(parts)
        .filter(|(_, text)| !text.is_empty())
        .map(|(code, text)| format!("{code}{text}"))
        .collect()
}

fn text_of(own: &mut HeaderFooter, pages: Pages, is_header: bool) -> &mut String {
    match (pages, is_header) {
        (Pages::Odd, true) => &mut own.odd_header,
        (Pages::Odd, false) => &mut own.odd_footer,
        (Pages::Even, true) => &mut own.even_header,
        (Pages::Even, false) => &mut own.even_footer,
        (Pages::First, true) => &mut own.first_header,
        (Pages::First, false) => &mut own.first_footer,
    }
}

impl PageSetup {
    fn part(&self, pages: Pages, (is_header, at): (bool, usize)) -> Outcome {
        let mut texts = self.read(|page| page.header_footer.clone())?;
        let [left, middle, right] = parts(text_of(&mut texts, pages, is_header));
        Ok(Value::text([left, middle, right].into_iter().nth(at).unwrap_or_default()))
    }

    fn set_part(&self, pages: Pages, (is_header, at): (bool, usize), new: String) -> Outcome<()> {
        self.change(|page| {
            let text = text_of(&mut page.header_footer, pages, is_header);
            let mut parts = parts(text);
            parts[at] = new;
            *text = joined(&parts);
        })
    }
}

pub(crate) const PARTS: [(&str, (bool, usize)); 6] = [
    ("LeftHeader", (true, 0)),
    ("CenterHeader", (true, 1)),
    ("RightHeader", (true, 2)),
    ("LeftFooter", (false, 0)),
    ("CenterFooter", (false, 1)),
    ("RightFooter", (false, 2)),
];

/// `PageSetup.FirstPage` and `EvenPage`
struct OtherPage {
    place: SheetPlace,
    pages: Pages,
}

impl HostObject for OtherPage {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Page")
    }
}

/// `HeaderFooter`: a part of a header or a footer.
struct Part {
    place: SheetPlace,
    pages: Pages,
    at: (bool, usize),
}

impl HostObject for Part {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "HeaderFooter")
    }
}

fn this<T: HostObject, R>(call: &Call<'_>, work: impl FnOnce(&T) -> Outcome<R>) -> Outcome<R> {
    let object = call.this.clone().ok_or_else(|| Fault::error(91))?;
    work(object.downcast::<T>().ok_or_else(|| Fault::error(438))?)
}

pub(crate) type Flag = (&'static str, fn(&mut Page) -> &mut bool);

pub(crate) const FLAGS: [Flag; 10] = [
    ("BlackAndWhite", |page| &mut page.is_black_and_white),
    ("Draft", |page| &mut page.is_draft),
    ("PrintGridlines", |page| &mut page.print_grid_lines),
    ("PrintHeadings", |page| &mut page.print_headings),
    ("CenterHorizontally", |page| &mut page.center_horizontally),
    ("CenterVertically", |page| &mut page.center_vertically),
    ("DifferentFirstPageHeaderFooter", |page| &mut page.header_footer.different_first),
    ("OddAndEvenPagesHeaderFooter", |page| &mut page.header_footer.different_odd_even),
    ("ScaleWithDocHeaderFooter", |page| &mut page.header_footer.scale_with_document),
    ("AlignMarginsHeaderFooter", |page| &mut page.header_footer.align_with_margins),
];

pub(crate) const MARGINS: [&str; 6] = ["LeftMargin", "RightMargin", "TopMargin", "BottomMargin", "HeaderMargin", "FooterMargin"];

fn add_setup(class: &mut ClassBuilder<'_, PageSetup>) {
    crate::common(class, |this| &this.0.excel, |this| this.0.excel.sheet_object(&this.0.book, this.0.id));
    for (name, flag) in FLAGS {
        class.member(CallKind::Get, format!("{name} As Boolean"), move |call| {
            this::<PageSetup, _>(call, |this| Ok(Value::Boolean(*flag(&mut this.read(Page::clone)?))))
        });
        class.member(CallKind::Let, format!("{name}(Value As Boolean)"), move |call| {
            let is_on = call.flag(0)?;
            this::<PageSetup, _>(call, |this| this.change(|page| *flag(page) = is_on)).map(|()| Value::Empty)
        });
    }
    for (at, name) in MARGINS.into_iter().enumerate() {
        class.member(CallKind::Get, format!("{name} As Double"), move |call| {
            this::<PageSetup, _>(call, |this| Ok(Value::Double(this.read(|page| page.margins[at])? * POINTS)))
        });
        class.member(CallKind::Let, format!("{name}(Value As Double)"), move |call| {
            let inches = call.number(0)? / POINTS;
            if !(0.0..=100.0).contains(&inches) {
                return Err(crate::excel::failed(format!("Unable to set the {name} property of the PageSetup class")));
            }
            this::<PageSetup, _>(call, |this| this.change(|page| page.margins[at] = inches)).map(|()| Value::Empty)
        });
    }
    for (name, at) in PARTS {
        class.member(CallKind::Get, format!("{name} As String"), move |call| {
            this::<PageSetup, _>(call, |this| this.part(Pages::Odd, at))
        });
        class.member(CallKind::Let, format!("{name}(Value As String)"), move |call| {
            let text = call.string(0)?;
            this::<PageSetup, _>(call, |this| this.set_part(Pages::Odd, at, text)).map(|()| Value::Empty)
        });
    }
    add_paper(class);
    class
        .get("PrintArea As String", |_, this| {
            Ok(Value::text(crate::reference::address_of(&this.ranges(PRINT_AREA)?, Default::default())))
        })
        .set("PrintArea(Value As String)", |call, this| {
            let text = call.string(0)?;
            let ranges = if text.trim().is_empty() { Vec::new() } else { range_argument(call, 0, &this.0.excel)?.areas()? };
            this.set_ranges(PRINT_AREA, &ranges)
        })
        .get("PrintTitleRows As String", |_, this| this.title(true))
        .set("PrintTitleRows(Value As String)", |call, this| this.set_title(call, true))
        .get("PrintTitleColumns As String", |_, this| this.title(false))
        .set("PrintTitleColumns(Value As String)", |call, this| this.set_title(call, false))
        .get("FirstPage As Page", |_, this| Ok(Object::new(OtherPage { place: this.0.clone(), pages: Pages::First }).into()))
        .get("EvenPage As Page", |_, this| Ok(Object::new(OtherPage { place: this.0.clone(), pages: Pages::Even }).into()));
}

fn add_paper(class: &mut ClassBuilder<'_, PageSetup>) {
    class
        .get("PaperSize As XlPaperSize", |_, this| Ok(Value::Long(this.read(|page| page.paper_size)? as i32)))
        .set("PaperSize(Value As XlPaperSize)", |call, this| {
            let size = u32::try_from(call.long(0)?).ok().filter(|size| (1..=256).contains(size)).ok_or_else(Fault::argument)?;
            this.change(|page| page.paper_size = size)
        })
        .get("Orientation As XlPageOrientation", |_, this| Ok(Value::Long(1 + i32::from(this.read(|page| page.is_landscape)?))))
        .set("Orientation(Value As XlPageOrientation)", |call, this| {
            let is_landscape = match call.long(0)? {
                1 => false,
                2 => true,
                _ => return Err(Fault::argument()),
            };
            this.change(|page| page.is_landscape = is_landscape)
        })
        .get("Order As XlOrder", |_, this| Ok(Value::Long(1 + i32::from(this.read(|page| page.over_then_down)?))))
        .set("Order(Value As XlOrder)", |call, this| {
            let over = call.long(0)? == 2;
            this.change(|page| page.over_then_down = over)
        })
        .get("Zoom As Variant", |_, this| {
            Ok(match this.read(|page| (page.fit_to, page.scale))? {
                (Some(_), _) => Value::Boolean(false),
                (None, scale) => Value::Long(scale as i32),
            })
        })
        .set("Zoom(Value)", |call, this| match call.plain(0)? {
            Value::Boolean(false) => this.change(|page| page.fit_to = Some(page.fit_to.unwrap_or((1, 1)))),
            other => {
                let scale = u32::try_from(other.to_i32()?).ok().filter(|scale| (10..=400).contains(scale));
                let scale =
                    scale.ok_or_else(|| crate::excel::failed("Unable to set the Zoom property of the PageSetup class"))?;
                this.change(|page| (page.fit_to, page.scale) = (None, scale))
            }
        })
        .get("FitToPagesWide As Variant", |_, this| Ok(pages_value(this.read(|page| page.fit_to.unwrap_or((1, 1)).0)?)))
        .set("FitToPagesWide(Value)", |call, this| {
            let pages = pages_of(call)?;
            this.change(|page| page.fit_to = Some((pages, page.fit_to.unwrap_or((1, 1)).1)))
        })
        .get("FitToPagesTall As Variant", |_, this| Ok(pages_value(this.read(|page| page.fit_to.unwrap_or((1, 1)).1)?)))
        .set("FitToPagesTall(Value)", |call, this| {
            let pages = pages_of(call)?;
            this.change(|page| page.fit_to = Some((page.fit_to.unwrap_or((1, 1)).0, pages)))
        })
        .get("FirstPageNumber As Long", |_, this| {
            Ok(Value::Long(this.read(|page| page.first_page_number)?.map_or(-4105, |number| number as i32)))
        })
        .set("FirstPageNumber(Value As Long)", |call, this| {
            let number = u32::try_from(call.long(0)?).ok();
            this.change(|page| page.first_page_number = number)
        })
        .get("PrintComments As XlPrintLocation", |_, this| Ok(number_of(&COMMENTS, this.read(|page| page.comments)?)))
        .set("PrintComments(Value As XlPrintLocation)", |call, this| {
            let comments = of_number(&COMMENTS, call.long(0)?)?;
            this.change(|page| page.comments = comments)
        })
        .get("PrintErrors As XlPrintErrors", |_, this| Ok(number_of(&ERRORS, this.read(|page| page.errors)?)))
        .set("PrintErrors(Value As XlPrintErrors)", |call, this| {
            let errors = of_number(&ERRORS, call.long(0)?)?;
            this.change(|page| page.errors = errors)
        })
        .get("PrintNotes As Boolean", |_, this| Ok(Value::Boolean(this.read(|page| page.comments != PrintComments::None)?)))
        .set("PrintNotes(Value As Boolean)", |call, this| {
            let comments = if call.flag(0)? { PrintComments::AtEnd } else { PrintComments::None };
            this.change(|page| page.comments = comments)
        })
        .get("PrintQuality([Index]) As Variant", |_, _| Ok(Value::Long(600)))
        .set("PrintQuality([Index], Value)", |_, _| Ok(()));
}

/// The pages of a fitted worksheet: `False` for as many as needed.
fn pages_value(pages: u32) -> Value {
    if pages == 0 {
        Value::Boolean(false)
    } else {
        Value::Long(pages as i32)
    }
}

fn pages_of(call: &mut Call<'_>) -> Outcome<u32> {
    match call.plain(0)? {
        Value::Boolean(false) => Ok(0),
        other => u32::try_from(other.to_i32()?).ok().filter(|pages| (1..=32_767).contains(pages)).ok_or_else(Fault::argument),
    }
}

// ---- Breaks ----

/// `HPageBreaks` and `VPageBreaks`: the breaks that were made by hand.
struct PageBreaks {
    place: SheetPlace,
    is_rows: bool,
}

impl HostObject for PageBreaks {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", if self.is_rows { "HPageBreaks" } else { "VPageBreaks" })
    }
}

/// `HPageBreak` and `VPageBreak`
struct PageBreak {
    place: SheetPlace,
    is_rows: bool,
    /// The first row or column behind the break.
    before: u32,
}

impl HostObject for PageBreak {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", if self.is_rows { "HPageBreak" } else { "VPageBreak" })
    }
}

fn breaks_of(page: &mut Page, is_rows: bool) -> &mut Vec<u32> {
    if is_rows {
        &mut page.row_breaks
    } else {
        &mut page.column_breaks
    }
}

impl PageBreaks {
    fn all(&self) -> Outcome<Vec<u32>> {
        PageSetup(self.place.clone()).read(|page| if self.is_rows { page.row_breaks.clone() } else { page.column_breaks.clone() })
    }

    fn one(&self, before: u32) -> Value {
        Object::new(PageBreak { place: self.place.clone(), is_rows: self.is_rows, before }).into()
    }
}

fn add_breaks(library: &mut Library) {
    const ITEMS: [(&str, &str, &str); 2] = [
        ("HPageBreaks", "Item(Index As Long) As HPageBreak", "Add(Before As Object) As HPageBreak"),
        ("VPageBreaks", "Item(Index As Long) As VPageBreak", "Add(Before As Object) As VPageBreak"),
    ];
    for (name, item, add) in ITEMS {
        library.class::<PageBreaks>(name, |class| {
            crate::common(class, |this| &this.place.excel, |this| this.place.excel.sheet_object(&this.place.book, this.place.id));
            class
                .get("Count As Long", |_, this| Ok(Value::Long(this.all()?.len() as i32)))
                .get(item, |call, this| {
                    let all = this.all()?;
                    Ok(this.one(all[place_of(call, 0, all.len(), |_| String::new())?]))
                })
                .is_default()
                .items(|_, this| Ok(listed(this.all()?.into_iter().map(|before| this.one(before)).collect())))
                .function(add, |call, this| {
                    let cell = range_argument(call, 0, &this.place.excel)?.corner()?;
                    let before = if this.is_rows { cell.row } else { cell.column };
                    if before == 0 {
                        return Err(Fault::argument());
                    }
                    let is_rows = this.is_rows;
                    PageSetup(this.place.clone()).change(|page| {
                        let breaks = breaks_of(page, is_rows);
                        breaks.push(before);
                        breaks.sort_unstable();
                        breaks.dedup();
                    })?;
                    Ok(this.one(before))
                });
        });
    }
    for name in ["HPageBreak", "VPageBreak"] {
        library.class::<PageBreak>(name, |class| {
            crate::common(class, |this| &this.place.excel, |this| this.place.excel.sheet_object(&this.place.book, this.place.id));
            class
                .get("Location As Range", |_, this| {
                    let (row, column) = if this.is_rows { (this.before, 0) } else { (0, this.before) };
                    Ok(Object::new(this.place.range(vec![RangeRef::cell(CellRef::new(row, column))])).into())
                })
                .get("Type As XlPageBreak", |_, _| Ok(Value::Long(MANUAL_BREAK)))
                .get("Extent As XlPageBreakExtent", |_, _| Ok(Value::Long(1)))
                .method("Delete", |_, this| {
                    let (is_rows, before) = (this.is_rows, this.before);
                    PageSetup(this.place.clone()).change(|page| breaks_of(page, is_rows).retain(|own| *own != before))
                });
        });
    }
}

pub(crate) fn add_to_sheet(class: &mut ClassBuilder<'_, SheetObject>) {
    class
        .get("HPageBreaks As HPageBreaks", |_, this| {
            Ok(Object::new(PageBreaks { place: this.place.clone(), is_rows: true }).into())
        })
        .get("VPageBreaks As VPageBreaks", |_, this| {
            Ok(Object::new(PageBreaks { place: this.place.clone(), is_rows: false }).into())
        })
        .method("ResetAllPageBreaks", |_, this| {
            PageSetup(this.place.clone()).change(|page| {
                page.row_breaks.clear();
                page.column_breaks.clear();
            })
        });
}

pub(crate) fn add(library: &mut Library) {
    library.class::<PageSetup>("PageSetup", add_setup);
    add_breaks(library);
    library.class::<OtherPage>("Page", |class| {
        for (name, at) in PARTS {
            class.member(CallKind::Get, format!("{name} As HeaderFooter"), move |call| {
                this::<OtherPage, _>(call, |this| {
                    Ok(Object::new(Part { place: this.place.clone(), pages: this.pages, at }).into())
                })
            });
        }
    });
    library.class::<Part>("HeaderFooter", |class| {
        class.get("Text As String", |_, this| PageSetup(this.place.clone()).part(this.pages, this.at)).is_default().set(
            "Text(Value As String)",
            |call, this| {
                let text = call.string(0)?;
                PageSetup(this.place.clone()).set_part(this.pages, this.at, text)
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::{joined, parts};

    #[test]
    fn headers_have_three_parts() {
        let split = parts("&LA && B&C&\"Arial\"Page &P&R&D");
        assert_eq!(split, ["A && B", "&\"Arial\"Page &P", "&D"].map(str::to_owned));
        assert_eq!(joined(&split), "&LA && B&C&\"Arial\"Page &P&R&D");
        assert_eq!(parts("plain")[1], "plain");
    }
}
