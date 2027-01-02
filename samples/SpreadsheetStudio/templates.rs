//! Workbooks to begin with. They are made by the same edits that a person makes.

use ferroui_openxml_charts::data::WorkbookData;
use ferroui_openxml_charts::edit::{create, series_of_table, ChartEditor, SeriesIn};
use ferroui_openxml_charts::{ChartKind, Part, Place, Stacking};
use ferroui_spreadsheet_core::conditional::{ConditionKind, ConditionalFormat, DataBar};
use ferroui_spreadsheet_core::drawing::{
    Anchor, AnchorBehavior, Drawing, DrawingContent, Marker, SparklineGroup, SparklineKind,
};
use ferroui_spreadsheet_core::edit::{Entry, Merge, Result};
use ferroui_spreadsheet_core::filter::TotalsFunction;
use ferroui_spreadsheet_core::style::{
    Border, BorderStyle, Exact, Fill, HorizontalAlignment, VerticalAlignment,
};
use ferroui_spreadsheet_core::validation::{DataValidation, ValidationKind};
use ferroui_spreadsheet_core::{
    parse_formula, CalculationEnvironment, CellRef, Color, Document, EditError, RangeRef, SheetId,
    StyleChange, Workbook,
};
use ferroui_spreadsheet_xlsx::DrawingObject;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// A kind of workbook, for the page with new workbooks.
pub struct Template {
    pub name: &'static str,
    build: Option<fn(&mut Writer) -> Result>,
}

impl Template {
    /// The empty workbook comes first.
    pub fn all() -> &'static [Self] {
        const ALL: &[Template] = &[
            Template {
                name: "Blank Workbook",
                build: None,
            },
            Template {
                name: "Household Budget",
                build: Some(budget),
            },
            Template {
                name: "Invoice",
                build: Some(invoice),
            },
            Template {
                name: "Sales Report",
                build: Some(sales),
            },
            Template {
                name: "Loan Calculator",
                build: Some(loan),
            },
            Template {
                name: "Project Plan",
                build: Some(project),
            },
            Template {
                name: "Expense Report",
                build: Some(expenses),
            },
            Template {
                name: "Weekly Schedule",
                build: Some(schedule),
            },
        ];
        ALL
    }

    /// A new workbook of this kind, with the results of its formulas.
    pub fn workbook(&self) -> Workbook {
        self.build().unwrap_or_default()
    }

    /// The same, and what went wrong when something did.
    pub(crate) fn build(&self) -> Result<Workbook> {
        let Some(build) = self.build else {
            return Ok(Workbook::default());
        };
        let book = Workbook::default();
        let environment = CalculationEnvironment {
            now: now(),
            ..CalculationEnvironment::default()
        };
        let sheet = book.active_sheet;
        let mut writer = Writer {
            document: Document::new(book, environment),
            sheet,
        };
        build(&mut writer)?;
        Ok(writer.document.workbook().clone())
    }
}

/// The time as the number of a date.
fn now() -> f64 {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH);
    // 1970 began 25,569 days after the day 0 of a workbook.
    25_569.0 + seconds.map_or(0.0, |seconds| seconds.as_secs_f64() / 86_400.0)
}

/// Writes into a worksheet.
struct Writer {
    document: Document,
    sheet: SheetId,
}

fn range(text: &str) -> Result<RangeRef> {
    let invalid = |_| EditError::Invalid("not a range of cells");
    text.parse().map_err(invalid)
}

const MONEY: &str = "$#,##0.00";
const WHOLE_MONEY: &str = "$#,##0";
const PERCENT: &str = "0.0%";
const DATE: &str = "mmm d, yyyy";

/// The color of the theme with a number, lighter or darker.
fn accent(number: u8, tint: f64) -> Color {
    Color::theme(3 + number, tint)
}

fn look() -> StyleChange {
    StyleChange::default()
}

fn filled(color: Color) -> StyleChange {
    StyleChange {
        fill: Some(Fill::solid(color)),
        ..look()
    }
}

fn number(format: &str) -> StyleChange {
    StyleChange {
        number_format: Some(format.into()),
        ..look()
    }
}

fn aligned(horizontal: HorizontalAlignment) -> StyleChange {
    StyleChange {
        horizontal: Some(horizontal),
        vertical: Some(VerticalAlignment::Center),
        ..look()
    }
}

/// A heading of columns: white letters on a dark ground.
fn heading(color: Color) -> StyleChange {
    StyleChange {
        bold: Some(true),
        font_color: Some(Color::theme(0, 0.0)),
        vertical: Some(VerticalAlignment::Center),
        ..filled(color)
    }
}

fn line(style: BorderStyle, color: Color) -> Option<Border> {
    Some(Border::new(style, color))
}

impl Writer {
    fn edit(&mut self, change: impl FnOnce(&mut Workbook, SheetId) -> Result) -> Result {
        let sheet = self.sheet;
        self.document.edit("Template", |book| change(book, sheet))
    }

    /// Types texts into the cells to the right of one.
    fn row(&mut self, first: &str, texts: &[&str]) -> Result {
        let (first, now) = (range(first)?.start, self.document.environment.now);
        self.edit(|book, sheet| {
            for (text, column) in texts.iter().zip(first.column..) {
                let cell = CellRef::new(first.row, column);
                if !text.is_empty() {
                    let entry = Entry { text, now };
                    book.enter(sheet, &[RangeRef::cell(cell)], cell, entry)?;
                }
            }
            Ok(())
        })
    }

    fn rows(&mut self, first: &str, rows: &[&[&str]]) -> Result {
        let start = range(first)?.start;
        for (texts, row) in rows.iter().zip(start.row..) {
            self.row(&CellRef::new(row, start.column).to_string(), texts)?;
        }
        Ok(())
    }

    /// Types a formula into all cells of a range, for its first one.
    fn fill(&mut self, cells: &str, text: &str) -> Result {
        let (cells, now) = (range(cells)?, self.document.environment.now);
        self.edit(|book, sheet| book.enter(sheet, &[cells], cells.start, Entry { text, now }))
    }

    fn format(&mut self, cells: &str, change: &StyleChange) -> Result {
        let cells = range(cells)?;
        self.edit(|book, sheet| book.format(sheet, &[cells], change))
    }

    /// The widths of columns, in letters.
    fn columns(&mut self, widths: &[(&str, f64)]) -> Result {
        for (columns, width) in widths {
            let columns = range(columns)?;
            self.edit(|book, sheet| {
                let (first, last) = (columns.start.column, columns.end.column);
                book.change_columns(sheet, first, last, |column| column.size = Some(*width))
            })?;
        }
        Ok(())
    }

    /// The height of rows, in points.
    fn height(&mut self, rows: &str, height: f64) -> Result {
        let rows = range(rows)?;
        self.edit(|book, sheet| {
            let (first, last) = (rows.start.row, rows.end.row);
            book.change_rows(sheet, first, last, |row| {
                row.size = Some(height);
                row.is_custom_size = true;
            })
        })
    }

    fn merge(&mut self, cells: &str, merge: Merge) -> Result {
        let cells = range(cells)?;
        self.edit(|book, sheet| book.merge(sheet, cells, merge))
    }

    /// A table without the buttons of a filter, and with totals below the columns from one to
    /// another.
    fn table(&mut self, cells: &str, name: &str, style: &str, totals: (usize, usize)) -> Result {
        let cells = range(cells)?;
        self.edit(|book, sheet| {
            let table = book.create_table(sheet, cells, true, Some(style.into()))?;
            book.rename_table(sheet, table, name)?;
            book.toggle_filter(sheet, cells)?;
            book.set_table_totals(sheet, table, true)?;
            for column in 1..(cells.end.column - cells.start.column + 1) as usize {
                let has_total = (totals.0..=totals.1).contains(&column);
                let function = if has_total {
                    TotalsFunction::Sum
                } else {
                    TotalsFunction::None
                };
                book.set_totals_function(sheet, table, column, function)?;
            }
            Ok(())
        })
    }

    fn rule(&mut self, cells: &str, kind: ConditionKind, style: StyleChange) -> Result {
        let cells = range(cells)?;
        let rule = ConditionalFormat {
            ranges: vec![cells],
            kind,
            style,
            stop_if_true: false,
            is_pivot: false,
        };
        self.edit(|book, sheet| book.add_conditional_format(sheet, rule))
    }

    /// A rule whose formula is for the first cell.
    fn formula_rule(&mut self, cells: &str, formula: &str, style: StyleChange) -> Result {
        let formula = Arc::new(parse_formula(formula)?);
        self.rule(cells, ConditionKind::Formula(formula), style)
    }

    fn bars(&mut self, cells: &str, color: Color) -> Result {
        let bar = DataBar {
            color,
            is_gradient: false,
            ..DataBar::default()
        };
        self.rule(cells, ConditionKind::DataBar(Box::new(bar)), look())
    }

    /// Lets one of some words be chosen.
    fn list(&mut self, cells: &str, words: &str) -> Result {
        let cells = range(cells)?;
        let words = Arc::new(parse_formula(&format!("\"{words}\""))?);
        let validation = DataValidation {
            kind: ValidationKind::List,
            formula1: Some(words),
            ..DataValidation::default()
        };
        self.edit(|book, sheet| book.set_validation(sheet, &[cells], Some(validation)))
    }

    fn sparklines(&mut self, cells: &str, source: &str, kind: SparklineKind) -> Result {
        let (cells, source) = (range(cells)?, range(source)?);
        let group = SparklineGroup {
            kind,
            color: accent(1, 0.0),
            high_color: accent(2, 0.0),
            show_high: true,
            ..SparklineGroup::default()
        };
        self.edit(|book, sheet| book.set_sparklines(sheet, cells, (sheet, source), group))
    }

    /// A chart of a table over the cells of `place`.
    fn chart(&mut self, title: &str, kind: ChartKind, table: &str, place: &str) -> Result {
        let (table, place) = (range(table)?, range(place)?);
        let (workbook, environment) = (self.document.workbook(), &self.document.environment);
        let data = WorkbookData {
            workbook,
            environment,
            sheet: self.sheet,
        };
        let series = series_of_table(data, table, kind, SeriesIn::Columns);
        let mut space = create(kind, &series, Place::Worksheet, workbook.dates);
        if let Ok(mut editor) = ChartEditor::new(&mut space, Place::Worksheet) {
            editor.set_title(Part::Title, Some(title));
        }
        let marker = |cell| Marker {
            cell,
            ..Marker::default()
        };
        let anchor = Anchor::TwoCells {
            from: marker(place.start),
            to: marker(CellRef::new(place.end.row + 1, place.end.column + 1)),
            behavior: AnchorBehavior::MoveAndSize,
        };
        let content = DrawingContent::Other(Arc::new(DrawingObject::of_chart(space)));
        let drawing = Drawing::new("Chart 1", anchor, content);
        self.edit(|book, sheet| book.add_drawing(sheet, drawing).map(|_| ()))
    }

    /// The name of the worksheet, what is frozen of it, and how it is printed.
    fn finish(&mut self, name: &str, frozen: (u32, u32), is_landscape: bool) -> Result {
        self.edit(|book, sheet| {
            book.rename_sheet(sheet, name)?;
            book.change_page(sheet, |page| {
                page.is_landscape = is_landscape;
                page.fit_to = Some((1, 0));
                page.center_horizontally = true;
            })?;
            if let Some(sheet) = book.sheet_mut(sheet) {
                sheet.view.show_grid_lines = false;
                sheet.view.frozen = frozen;
            }
            Ok(())
        })
    }

    /// The title at the top, over a colored ground.
    fn title(&mut self, cells: &str, title: &str, color: Color) -> Result {
        let first = range(cells)?.start.to_string();
        self.row(&first, &[title])?;
        self.format(
            cells,
            &StyleChange {
                font_size: Some(Exact(22.0)),
                font_color: Some(Color::theme(0, 0.0)),
                vertical: Some(VerticalAlignment::Center),
                indent: Some(1),
                ..filled(color)
            },
        )?;
        self.height(&first, 44.0)
    }

    fn total(&mut self, cells: &str) -> Result {
        self.format(
            cells,
            &StyleChange {
                bold: Some(true),
                top: line(BorderStyle::Thin, accent(1, -0.25)),
                bottom: line(BorderStyle::Double, accent(1, -0.25)),
                ..look()
            },
        )
    }
}

fn budget(at: &mut Writer) -> Result {
    at.columns(&[("A:A", 2.0), ("B:B", 24.0), ("C:E", 13.0), ("F:F", 3.0)])?;
    at.columns(&[("G:L", 9.5)])?;
    at.title("B1:L1", "Household Budget", accent(6, -0.25))?;
    at.row("B2", &["=\"Month of \"&TEXT(TODAY(),\"mmmm yyyy\")"])?;
    at.format(
        "B2",
        &StyleChange {
            italic: Some(true),
            font_color: Some(Color::theme(1, 0.5)),
            ..look()
        },
    )?;
    at.rows(
        "B4",
        &[
            &["Income", "Planned", "Actual", "Difference"],
            &["Salary", "4200", "4200"],
            &["Second Income", "800", "925"],
            &["Interest", "35", "31.40"],
            &["Total Income"],
        ],
    )?;
    at.fill("C8:D8", "=SUM(C5:C7)")?;
    at.fill("E5:E8", "=D5-C5")?;
    at.rows(
        "B10",
        &[
            &["Expenses", "Planned", "Actual", "Difference"],
            &["Housing", "1450", "1450"],
            &["Food", "620", "688.15"],
            &["Transport", "240", "211.60"],
            &["Utilities", "185", "179.20"],
            &["Insurance", "210", "210"],
            &["Health", "90", "42.50"],
            &["Leisure", "260", "318.75"],
            &["Savings", "700", "700"],
            &["Other", "150", "96.30"],
            &["Total Expenses"],
        ],
    )?;
    at.fill("C20:D20", "=SUM(C11:C19)")?;
    at.fill("E11:E20", "=C11-D11")?;
    at.rows(
        "B22",
        &[&["Left at the End", "=C8-C20", "=D8-D20", "=D22-C22"]],
    )?;
    for cells in ["B4:E4", "B10:E10"] {
        at.format(cells, &heading(accent(6, -0.25)))?;
    }
    at.format("C4:E4", &aligned(HorizontalAlignment::Right))?;
    at.format("C10:E10", &aligned(HorizontalAlignment::Right))?;
    at.format("C5:E22", &number("$#,##0.00;[Red]-$#,##0.00"))?;
    at.format(
        "B5:E19",
        &StyleChange {
            inner_horizontal: line(BorderStyle::Hair, Color::theme(0, -0.35)),
            ..look()
        },
    )?;
    for cells in ["B8:E8", "B20:E20", "B22:E22"] {
        at.total(cells)?;
    }
    at.format("B22:E22", &filled(accent(6, 0.8)))?;
    at.bars("D11:D19", accent(6, 0.4))?;
    at.chart(
        "Planned and Actual Expenses",
        ChartKind::Bar(Stacking::None),
        "B10:D19",
        "G4:L22",
    )?;
    at.finish("Budget", (0, 0), true)
}

fn invoice(at: &mut Writer) -> Result {
    at.columns(&[("A:A", 2.0), ("B:B", 38.0), ("C:C", 10.0), ("D:E", 15.0)])?;
    at.title("B1:E1", "INVOICE", accent(1, -0.5))?;
    at.rows(
        "B3",
        &[
            &["Your Company", "", "Invoice No.", "1001"],
            &["123 Street, City", "", "Date", "=TODAY()"],
            &["phone 555 0100", "", "Due", "=E4+30"],
            &[],
            &["Bill To"],
            &["Name of the Customer"],
            &["Address of the Customer"],
        ],
    )?;
    at.format(
        "B3",
        &StyleChange {
            bold: Some(true),
            font_size: Some(Exact(14.0)),
            ..look()
        },
    )?;
    at.format(
        "D3:D5",
        &StyleChange {
            bold: Some(true),
            font_color: Some(accent(1, -0.5)),
            ..look()
        },
    )?;
    at.format("B7", &heading(accent(1, -0.25)))?;
    at.format("E4:E5", &number(DATE))?;
    at.format("B3:D5", &aligned(HorizontalAlignment::Left))?;
    at.format("E3:E5", &aligned(HorizontalAlignment::Right))?;
    at.rows(
        "B11",
        &[
            &["Description", "Quantity", "Unit Price", "Amount"],
            &["Design of the website", "24", "85"],
            &["Photographs", "12", "40"],
            &["Hosting, one year", "1", "180"],
            &["Training", "3", "95"],
        ],
    )?;
    at.fill("E12:E22", "=IF(C12=\"\",\"\",C12*D12)")?;
    at.format("B11:E11", &heading(accent(1, -0.5)))?;
    at.format("C11:E11", &aligned(HorizontalAlignment::Right))?;
    at.format("D12:E22", &number(MONEY))?;
    at.format(
        "B12:E22",
        &StyleChange {
            inner_horizontal: line(BorderStyle::Hair, Color::theme(0, -0.35)),
            bottom: line(BorderStyle::Thin, accent(1, -0.5)),
            ..look()
        },
    )?;
    at.rows(
        "D23",
        &[
            &["Subtotal", "=SUM(E12:E22)"],
            &["Tax Rate", "8.5%"],
            &["Tax", "=ROUND(E23*E24,2)"],
            &["Total", "=E23+E25"],
        ],
    )?;
    for cell in ["E23", "E25", "E26"] {
        at.format(cell, &number(MONEY))?;
    }
    at.total("D26:E26")?;
    at.format("D26:E26", &filled(accent(1, 0.8)))?;
    at.row("B28", &["Thank you for your business!"])?;
    at.format(
        "B28:E28",
        &StyleChange {
            italic: Some(true),
            horizontal: Some(HorizontalAlignment::CenterAcrossSelection),
            ..look()
        },
    )?;
    at.finish("Invoice", (0, 0), false)
}

fn sales(at: &mut Writer) -> Result {
    at.columns(&[("A:A", 2.0), ("B:B", 16.0), ("C:F", 11.0), ("G:G", 12.5)])?;
    at.columns(&[("H:H", 11.0), ("I:I", 16.0)])?;
    at.title("B1:I1", "Sales Report", accent(1, -0.25))?;
    at.rows(
        "B3",
        &[
            &["Region", "Q1", "Q2", "Q3", "Q4", "Year", "Share", "Trend"],
            &["North", "184300", "201250", "215900", "248700"],
            &["South", "142800", "138400", "151200", "163950"],
            &["East", "97600", "112300", "128750", "149100"],
            &["West", "210500", "198700", "224600", "239800"],
            &["Online", "88400", "126900", "171300", "232600"],
        ],
    )?;
    at.fill("G4:G8", "=SUM(C4:F4)")?;
    at.fill("H4:H8", "=G4/SUM(G$4:G$8)")?;
    at.table("B3:I8", "Sales", "TableStyleMedium2", (1, 5))?;
    at.format("C4:G9", &number(WHOLE_MONEY))?;
    at.format("H4:H9", &number(PERCENT))?;
    at.format("C3:H3", &aligned(HorizontalAlignment::Right))?;
    at.height("B4:B9", 24.0)?;
    at.format(
        "B3:I9",
        &StyleChange {
            vertical: Some(VerticalAlignment::Center),
            ..look()
        },
    )?;
    at.sparklines("I4:I8", "C4:F8", SparklineKind::Column)?;
    at.bars("H4:H8", accent(1, 0.6))?;
    at.chart(
        "Sales by Quarter",
        ChartKind::Column(Stacking::None),
        "B3:F8",
        "B11:I28",
    )?;
    at.finish("Sales", (3, 0), true)
}

fn loan(at: &mut Writer) -> Result {
    at.columns(&[("A:A", 2.0), ("B:B", 14.0), ("C:E", 15.0)])?;
    at.columns(&[("F:F", 21.0), ("G:G", 15.0)])?;
    at.title("B1:G1", "Loan Calculator", accent(5, -0.5))?;
    at.rows(
        "B3",
        &[
            &[
                "Amount",
                "",
                "250000",
                "",
                "Monthly Payment",
                "=-PMT(D4/12,D5*12,D3)",
            ],
            &[
                "Interest Rate",
                "",
                "4.25%",
                "",
                "Number of Payments",
                "=D5*12",
            ],
            &["Years", "", "20", "", "Total Interest", "=SUM(E9:E368)"],
            &[
                "First Payment",
                "",
                "=EDATE(TODAY(),1)",
                "",
                "Total Cost",
                "=D3+G5",
            ],
        ],
    )?;
    at.format("D3", &number(WHOLE_MONEY))?;
    at.format("D4", &number("0.00%"))?;
    at.format("D6", &number(DATE))?;
    for cell in ["G3", "G5", "G6"] {
        at.format(cell, &number(MONEY))?;
    }
    for cells in ["B3:B6", "F3:F6"] {
        at.format(
            cells,
            &StyleChange {
                bold: Some(true),
                font_color: Some(accent(5, -0.5)),
                ..look()
            },
        )?;
    }
    // What can be changed has the style of an input.
    at.edit(|book, sheet| book.apply_named_style(sheet, &[range("D3:D5")?], "Input"))?;
    at.format("D3", &number(WHOLE_MONEY))?;
    at.format("D4", &number("0.00%"))?;
    at.row(
        "B8",
        &["No.", "Date", "Payment", "Interest", "Principal", "Balance"],
    )?;
    at.fill("B9:B368", "=IF(ROW()-8<=$G$4,ROW()-8,\"\")")?;
    at.fill("C9:C368", "=IF(B9=\"\",\"\",EDATE($D$6,B9-1))")?;
    at.fill("D9:D368", "=IF(B9=\"\",\"\",$G$3)")?;
    at.row("E9", &["=D3*D4/12"])?;
    at.fill("E10:E368", "=IF(B10=\"\",\"\",G9*$D$4/12)")?;
    at.fill("F9:F368", "=IF(B9=\"\",\"\",D9-E9)")?;
    at.row("G9", &["=D3-F9"])?;
    at.fill("G10:G368", "=IF(B10=\"\",\"\",MAX(0,G9-F10))")?;
    at.format("B8:G8", &heading(accent(5, -0.5)))?;
    at.format("B8:G8", &aligned(HorizontalAlignment::Center))?;
    at.format("B9:B368", &aligned(HorizontalAlignment::Center))?;
    at.format("C9:C368", &number(DATE))?;
    at.format("D9:G368", &number(MONEY))?;
    let band = filled(accent(5, 0.8));
    at.formula_rule("B9:G368", "AND($B9<>\"\",MOD(ROW(),2)=0)", band)?;
    at.finish("Loan", (8, 0), false)?;
    let titles = RangeRef::rows(7, 7);
    at.edit(|book, sheet| book.set_sheet_name(sheet, "_xlnm.Print_Titles", &[titles]))
}

fn project(at: &mut Writer) -> Result {
    at.columns(&[("A:A", 2.0), ("B:B", 26.0), ("C:C", 11.0), ("D:D", 12.0)])?;
    at.columns(&[("E:E", 7.0), ("F:F", 12.0), ("G:G", 11.0), ("H:AK", 3.4)])?;
    at.title("B1:AK1", "Project Plan", accent(4, -0.5))?;
    at.row(
        "B2",
        &["Start of the project", "", "=TODAY()-WEEKDAY(TODAY(),2)+1"],
    )?;
    at.format("D2", &number(DATE))?;
    at.row("B4", &["Task", "Person", "Start", "Days", "End", "Status"])?;
    at.rows(
        "B5",
        &[
            &["Collect requirements", "Alex", "=D2", "4", "", "Done"],
            &["Draft the design", "Sam", "=F5+1", "5", "", "Done"],
            &["Review", "Alex", "=F6+1", "2", "", "In Progress"],
            &[
                "Build the first part",
                "Kim",
                "=F7+1",
                "7",
                "",
                "In Progress",
            ],
            &[
                "Build the second part",
                "Robin",
                "=F7+3",
                "8",
                "",
                "Not Started",
            ],
            &["Test", "Sam", "=F9+1", "5", "", "Not Started"],
            &["Release", "Kim", "=F10+1", "1", "", "Not Started"],
        ],
    )?;
    at.fill("F5:F11", "=D5+E5-1")?;
    at.fill("H4", "=D2")?;
    at.fill("I4:AK4", "=H4+1")?;
    at.format("H4:AK4", &number("d"))?;
    at.format("D5:D11", &number("mmm d"))?;
    at.format("F5:F11", &number("mmm d"))?;
    at.format("B4:AK4", &heading(accent(4, -0.5)))?;
    at.format("D4:AK4", &aligned(HorizontalAlignment::Center))?;
    at.format("D5:G11", &aligned(HorizontalAlignment::Center))?;
    at.height("B5:B11", 22.0)?;
    at.format(
        "B5:AK11",
        &StyleChange {
            vertical: Some(VerticalAlignment::Center),
            inner_horizontal: line(BorderStyle::Hair, Color::theme(0, -0.35)),
            bottom: line(BorderStyle::Thin, Color::theme(0, -0.35)),
            ..look()
        },
    )?;
    at.list("G5:G11", "Not Started,In Progress,Done")?;
    // A later rule comes before the others.
    let weekend = filled(Color::theme(0, -0.15));
    at.formula_rule("H4:AK11", "WEEKDAY(H$4,2)>5", weekend)?;
    let is_here = "AND(H$4>=$D5,H$4<=$F5)";
    at.formula_rule("H5:AK11", is_here, filled(accent(4, 0.0)))?;
    let done = format!("AND({is_here},$G5=\"Done\")");
    at.formula_rule("H5:AK11", &done, filled(accent(6, 0.0)))?;
    at.formula_rule(
        "G5:G11",
        "$G5=\"Done\"",
        StyleChange {
            font_color: Some(accent(6, -0.5)),
            ..filled(accent(6, 0.8))
        },
    )?;
    at.formula_rule(
        "G5:G11",
        "$G5=\"In Progress\"",
        StyleChange {
            font_color: Some(accent(4, -0.5)),
            ..filled(accent(4, 0.8))
        },
    )?;
    at.finish("Plan", (4, 0), true)
}

fn expenses(at: &mut Writer) -> Result {
    at.columns(&[("A:A", 2.0), ("B:B", 13.0), ("C:C", 30.0), ("D:D", 14.0)])?;
    at.columns(&[("E:E", 12.0), ("F:F", 3.0), ("G:G", 14.0), ("H:H", 12.0)])?;
    at.columns(&[("I:I", 10.0)])?;
    at.title("B1:I1", "Expense Report", accent(2, -0.25))?;
    at.rows(
        "B3",
        &[
            &["Date", "Description", "Category", "Amount"],
            &["=TODAY()-12", "Train to the customer", "Travel", "86.40"],
            &["=TODAY()-12", "Hotel, two nights", "Lodging", "274"],
            &["=TODAY()-11", "Lunch with the team", "Meals", "62.85"],
            &["=TODAY()-10", "Taxi", "Travel", "23.50"],
            &["=TODAY()-10", "Dinner", "Meals", "41.20"],
            &["=TODAY()-6", "Paper and toner", "Supplies", "118.75"],
            &["=TODAY()-4", "Parking", "Travel", "18"],
            &["=TODAY()-2", "Books", "Supplies", "54.90"],
        ],
    )?;
    at.table("B3:E11", "Expenses", "TableStyleMedium3", (3, 3))?;
    at.format("B4:B11", &number(DATE))?;
    at.format("B4:B11", &aligned(HorizontalAlignment::Left))?;
    at.format("E4:E12", &number(MONEY))?;
    at.list("D4:D11", "Travel,Lodging,Meals,Supplies,Other")?;
    at.rows(
        "G3",
        &[
            &["Category", "Amount", "Share"],
            &["Travel"],
            &["Lodging"],
            &["Meals"],
            &["Supplies"],
            &["Other"],
            &["Total", "=SUM(H4:H8)"],
        ],
    )?;
    at.fill("H4:H8", "=SUMIFS(E$4:E$11,D$4:D$11,G4)")?;
    at.fill("I4:I8", "=IF(H$9=0,0,H4/H$9)")?;
    at.format("G3:I3", &heading(accent(2, -0.25)))?;
    at.format("H3:I3", &aligned(HorizontalAlignment::Right))?;
    at.format("H4:H9", &number(MONEY))?;
    at.format("I4:I8", &number("0%"))?;
    at.total("G9:I9")?;
    at.chart("By Category", ChartKind::Doughnut, "G3:H8", "B14:I30")?;
    at.finish("Expenses", (3, 0), false)
}

fn schedule(at: &mut Writer) -> Result {
    at.columns(&[("A:A", 2.0), ("B:B", 10.0), ("C:I", 15.0)])?;
    at.title("B1:I1", "Weekly Schedule", Color::theme(3, 0.0))?;
    at.row("B2", &["Week of", "=TODAY()-WEEKDAY(TODAY(),2)+1"])?;
    at.format("C2", &number(DATE))?;
    at.format("C2", &aligned(HorizontalAlignment::Left))?;
    at.row("B4", &["Time", "=C2"])?;
    at.fill("D4:I4", "=C4+1")?;
    at.format("C4:I4", &number("ddd d"))?;
    at.format("B4:I4", &heading(Color::theme(3, 0.0)))?;
    at.format("B4:I4", &aligned(HorizontalAlignment::Center))?;
    at.row("B5", &["8:00"])?;
    at.fill("B6:B17", "=B5+TIME(1,0,0)")?;
    at.format("B5:B17", &number("h:mm AM/PM"))?;
    at.format("B5:B17", &aligned(HorizontalAlignment::Center))?;
    at.height("B4:B17", 26.0)?;
    let lines = line(BorderStyle::Thin, Color::theme(0, -0.25));
    at.format(
        "B5:I17",
        &StyleChange {
            left: lines,
            right: lines,
            top: lines,
            bottom: lines,
            inner_horizontal: lines,
            inner_vertical: lines,
            wrap: Some(true),
            vertical: Some(VerticalAlignment::Center),
            ..look()
        },
    )?;
    at.format("H5:I17", &filled(Color::theme(0, -0.05)))?;
    for (cells, text, color) in [
        ("C6:C7", "Team meeting", 1),
        ("D8:D10", "Workshop", 2),
        ("E9:E9", "Dentist", 4),
        ("F6:F8", "Focus time", 5),
        ("G13:G14", "Review", 6),
    ] {
        let first = range(cells)?;
        if first.cell_count() > 1 {
            at.merge(cells, Merge::Center)?;
        }
        at.row(&first.start.to_string(), &[text])?;
        at.format(
            cells,
            &StyleChange {
                bold: Some(true),
                horizontal: Some(HorizontalAlignment::Center),
                vertical: Some(VerticalAlignment::Center),
                ..filled(accent(color, 0.6))
            },
        )?;
    }
    at.finish("Week", (4, 0), true)
}
