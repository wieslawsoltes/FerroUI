//! Documents to begin with. They are made by the same edits that a person makes.

use ferroui_word_model::edit::{
    Editor, NoSource, PageNumberPlace, SectionScope, Selection, StyleSet,
};
use ferroui_word_model::{
    Color, Columns, DateTime, Document, Justification, ParagraphProps, Path, Position, RunProps,
    SectionStart, StoryId, TableLook, ThemeColor,
};

/// A kind of document, for the page with new documents.
pub struct Template {
    pub name: &'static str,
    build: Option<fn(&mut Writer)>,
}

impl Template {
    /// The empty document comes first.
    pub fn all() -> &'static [Self] {
        const ALL: &[Template] = &[
            Template {
                name: "Blank Document",
                build: None,
            },
            Template {
                name: "Letter",
                build: Some(letter),
            },
            Template {
                name: "Report",
                build: Some(report),
            },
            Template {
                name: "Resume",
                build: Some(resume),
            },
            Template {
                name: "Meeting Minutes",
                build: Some(minutes),
            },
            Template {
                name: "Newsletter",
                build: Some(newsletter),
            },
            Template {
                name: "Invoice",
                build: Some(invoice),
            },
            Template {
                name: "Project Plan",
                build: Some(plan),
            },
        ];
        ALL
    }

    /// A new document of this kind.
    pub fn document(&self) -> Document {
        let Some(build) = self.build else {
            return Document::blank();
        };
        let mut writer = Writer(Editor::new(Document::blank()));
        build(&mut writer);
        let mut editor = writer.0;
        editor.set_caret(editor.document().start_of(StoryId::BODY));
        editor.document().clone()
    }
}

/// Writes at the end of a document.
struct Writer(Editor);

/// The colors of a template: text, paper, a second pair, six accents and those of links.
type Colors = [[u8; 3]; 12];

const INK: Colors = [
    [0x1E, 0x24, 0x2B],
    [0xFF, 0xFF, 0xFF],
    [0x24, 0x3B, 0x53],
    [0xEE, 0xF2, 0xF6],
    [0x2B, 0x6C, 0xA3],
    [0xD9, 0x7B, 0x29],
    [0x3A, 0x8F, 0x6B],
    [0xB8, 0x4A, 0x4A],
    [0x6B, 0x5B, 0x95],
    [0x4F, 0x9D, 0xA6],
    [0x2B, 0x6C, 0xA3],
    [0x6B, 0x5B, 0x95],
];
const LEAF: Colors = [
    [0x22, 0x2B, 0x22],
    [0xFF, 0xFF, 0xFF],
    [0x2F, 0x4F, 0x3A],
    [0xF0, 0xF5, 0xEC],
    [0x3E, 0x7D, 0x4E],
    [0xC2, 0x8A, 0x2C],
    [0x6A, 0x9A, 0x3C],
    [0x2F, 0x84, 0x84],
    [0x8C, 0x6A, 0x45],
    [0xB3, 0x54, 0x3A],
    [0x2F, 0x84, 0x84],
    [0x8C, 0x6A, 0x45],
];

fn accent(color: ThemeColor, colors: &Colors, index: usize) -> Color {
    Color::Theme {
        color,
        tint: None,
        shade: None,
        rgb: colors[index],
    }
}

impl Writer {
    fn look(&mut self, colors: &Colors, fonts: (&str, &str), set: &str) {
        self.0.set_theme("Document", colors, fonts.0, fonts.1);
        let set = StyleSet::all().iter().find(|known| known.name == set);
        if let Some(set) = set {
            self.0.set_style_set(set);
        }
    }

    /// Goes to the end, behind a table as well.
    fn end(&mut self) {
        let end = self.0.document().end_of(StoryId::BODY);
        self.0.set_caret(end);
    }

    /// Writes a paragraph with a style, and begins the next one without it.
    fn line(&mut self, style: &str, text: &str) {
        self.end();
        self.0.insert_text(text);
        self.0.set_style_by_name(style);
        self.0.new_paragraph();
        self.0.set_style_by_name("Normal");
        self.0.clear_format();
    }

    fn text(&mut self, text: &str) {
        self.line("Normal", text);
    }

    /// Formats the last paragraph that was written.
    fn last(&mut self, run: &RunProps, paragraph: &ParagraphProps) {
        let blocks = self.0.document().body().blocks.len();
        let Some(index) = blocks.checked_sub(2) else {
            return;
        };
        let start = Position::new(StoryId::BODY, Path::top(index), 0);
        let length = self.0.document().paragraph(&start);
        let length = length.map_or(0, |paragraph| paragraph.text.len());
        let end = start.with_offset(length);
        self.0.select(Selection::new(start, end));
        self.0.format_text(run);
        self.0.format_paragraphs(paragraph);
        self.end();
    }

    fn items(&mut self, style: &str, items: &[&str]) {
        for item in items {
            self.line(style, item);
        }
    }

    /// A table with the first line as its head.
    fn table(&mut self, style: &str, rows: &[&[&str]], look: TableLook) {
        self.end();
        let columns = rows.first().map_or(1, |row| row.len());
        self.0.insert_table(rows.len(), columns);
        self.0.set_table_style_by_name(style);
        self.0.change_table(|table| table.look = Some(look));
        let cells = rows.iter().flat_map(|row| row.iter());
        for (index, text) in cells.enumerate() {
            if index > 0 {
                self.0.next_cell(true);
            }
            self.0.insert_text(text);
        }
        self.end();
    }

    fn margins(&mut self, sides: i32, ends: i32) {
        self.0.change_page(SectionScope::Document, &mut |section| {
            if let Some(margins) = &mut section.margins {
                (margins.left, margins.right) = (sides, sides);
                (margins.top, margins.bottom) = (ends, ends);
            }
        });
    }

    fn page_numbers(&mut self) {
        let place = PageNumberPlace::Footer(Justification::Center);
        self.0.insert_page_number(place, None);
        self.end();
    }
}

/// Today, or some days later, as it is written in a letter.
fn date(days: i64) -> String {
    let now = ferroui_base::utilities::DateTime::now();
    let today = DateTime {
        year: now.year(),
        month: now.month() as u8,
        day: now.day() as u8,
        hour: 12,
        minute: 0,
        second: 0,
    };
    let date = DateTime::from_seconds(today.seconds() + days * 86_400);
    date.format("MMMM d, yyyy", None, &NoSource)
}

fn plain() -> (RunProps, ParagraphProps) {
    (RunProps::default(), ParagraphProps::default())
}

fn gap(before: i32, after: i32) -> ParagraphProps {
    ParagraphProps {
        before: Some(before),
        after: Some(after),
        ..ParagraphProps::default()
    }
}

fn letter(page: &mut Writer) {
    page.look(&INK, ("Georgia", "Calibri"), "Simple");
    page.line("Title", "Your Name");
    page.last(
        &RunProps {
            color: Some(accent(ThemeColor::Accent1, &INK, 4)),
            ..RunProps::default()
        },
        &gap(0, 0),
    );
    page.line(
        "Subtitle",
        "Street and number, City  |  Phone  |  name@example.com",
    );
    page.last(&plain().0, &gap(0, 600));
    page.text(&date(0));
    page.last(&plain().0, &gap(0, 360));
    for line in [
        "Name of the person",
        "Title",
        "Company",
        "Street and number, City",
    ] {
        page.text(line);
        page.last(&plain().0, &gap(0, 0));
    }
    page.text("Dear reader,");
    page.last(&plain().0, &gap(360, 160));
    page.text(
        "Write here why you get in touch. The first paragraph says in one or two sentences what \
         the letter is about, so that the reader knows at once whether it is for them.",
    );
    page.text(
        "The next paragraphs give what is needed to decide: what was agreed, what has changed, \
         and until when you would like an answer. To replace this text, select a paragraph and \
         start to type.",
    );
    page.text("Thank you for your time. I am looking forward to hearing from you.");
    page.text("Yours sincerely,");
    page.last(&plain().0, &gap(360, 720));
    page.text("Your Name");
}

fn report(page: &mut Writer) {
    page.look(&INK, ("Calibri Light", "Calibri"), "Elegant");
    page.line("Title", "Annual Report");
    page.line(
        "Subtitle",
        "What was done, what it cost, and what comes next",
    );
    page.line("heading 1", "Summary");
    page.text(
        "The summary is what most people read. It names the three results that matter and the \
         decision that is asked for. Everything after it is there to support them.",
    );
    page.items(
        "List Bullet",
        &[
            "Income grew in every quarter and is above the plan.",
            "Two of the five projects were finished early.",
            "The cost of energy is the largest risk of the next year.",
        ],
    );
    page.line("heading 1", "Results");
    page.line("heading 2", "Income and cost");
    page.text("All numbers are in thousands. The last column compares them with the year before.");
    page.table(
        "Grid Table 4 Accent 1",
        &[
            &["", "First half", "Second half", "Change"],
            &["Income", "1,240", "1,385", "+12 %"],
            &["Cost", "870", "905", "+4 %"],
            &["Result", "370", "480", "+30 %"],
        ],
        TableLook {
            last_row: true,
            ..TableLook::default()
        },
    );
    page.line("heading 2", "Projects");
    page.text(
        "Each project has one page with its goal, its state and its budget. Add a heading for each \
         of them, and the table of contents will list it after an update.",
    );
    page.line(
        "Quote",
        "Measure what matters, and write down how you measured it.",
    );
    page.line("heading 1", "Outlook");
    page.text("Say here what is planned for the next year, and what depends on other people.");
    page.page_numbers();
}

fn resume(page: &mut Writer) {
    page.look(&LEAF, ("Trebuchet MS", "Trebuchet MS"), "Ruled");
    page.margins(1_080, 1_080);
    page.line("Title", "Your Name");
    page.last(
        &RunProps {
            color: Some(accent(ThemeColor::Accent1, &LEAF, 4)),
            ..RunProps::default()
        },
        &gap(0, 0),
    );
    page.line(
        "Subtitle",
        "City  |  Phone  |  name@example.com  |  example.com/you",
    );
    page.line("heading 1", "Profile");
    page.text(
        "Two or three sentences about what you do best, and what you are looking for. Leave out \
         what everybody says about themselves.",
    );
    page.line("heading 1", "Experience");
    for (place, work) in [
        (
            "Title, Company  |  2022 - today",
            [
                "What you were responsible for, with a number that shows how large it was.",
                "What became better because of you.",
            ],
        ),
        (
            "Title, Company  |  2018 - 2022",
            [
                "A project that you are proud of, and your part in it.",
                "Tools and methods that you used every day.",
            ],
        ),
    ] {
        page.line("heading 2", place);
        page.items("List Bullet", &work);
    }
    page.line("heading 1", "Education");
    page.line("heading 2", "Degree, School  |  2014 - 2018");
    page.text("The subject, and what you wrote your thesis about.");
    page.line("heading 1", "Skills");
    page.table(
        "Plain Table 4",
        &[
            &["Languages", "English (fluent), Spanish (good)"],
            &["Tools", "The programs that matter for the job"],
            &["Others", "First aid, driving license"],
        ],
        TableLook {
            first_row: false,
            first_column: true,
            no_row_bands: true,
            ..TableLook::default()
        },
    );
}

fn minutes(page: &mut Writer) {
    page.look(&INK, ("Calibri", "Calibri"), "Shaded");
    page.line("Title", "Meeting Minutes");
    page.table(
        "Table Grid Light",
        &[
            &["Date", &format!("{}, 10:00", date(0))],
            &["Place", "Room 2, and online"],
            &["Present", "Names of those who were there"],
            &["Written by", "Your name"],
        ],
        TableLook {
            first_row: false,
            first_column: true,
            ..TableLook::default()
        },
    );
    page.line("heading 1", "Topics");
    page.items(
        "List Number",
        &[
            "What was open from the last meeting",
            "State of the project",
            "Budget for the next quarter",
        ],
    );
    page.line("heading 1", "Decisions");
    page.items(
        "List Bullet",
        &[
            "What was decided, in a sentence that can be understood in a year.",
            "Who was against it, when that matters.",
        ],
    );
    page.line("heading 1", "To do");
    page.table(
        "Grid Table 4 Accent 1",
        &[
            &["What", "Who", "Until"],
            &["Send the offer to the customer", "Name", &date(7)],
            &["Order the samples", "Name", &date(14)],
            &["Prepare the next meeting", "Name", &date(28)],
        ],
        TableLook::default(),
    );
}

fn newsletter(page: &mut Writer) {
    page.look(&LEAF, ("Georgia", "Georgia"), "Centered");
    page.margins(1_080, 1_080);
    page.line("Title", "The Neighborhood News");
    page.line("Subtitle", "Issue 1  |  What happens around the corner");
    page.end();
    page.0.insert_section_break(SectionStart::Continuous);
    page.end();
    page.0.change_page(SectionScope::Selected, &mut |section| {
        section.columns = Some(Columns {
            count: 2,
            space: 480,
            separator: true,
            ..Columns::default()
        });
    });
    page.line("heading 1", "The garden opens again");
    page.text(
        "From the first weekend of March the garden behind the school is open every day. The beds \
         were dug over in autumn, and there are still four of them without an owner. Whoever wants \
         one finds the list at the gate.",
    );
    page.text(
        "The water barrels are new. They hold twice as much as the old ones, so the long way to \
         the pump is only needed in a very dry summer.",
    );
    page.line("heading 1", "Evenings with music");
    page.text(
        "On the last Friday of each month the library stays open until ten. Bring an instrument, \
         or only your ears. The first evening belongs to the choir.",
    );
    page.line(
        "Quote",
        "I came to return a book and stayed for three songs.",
    );
    page.line("heading 1", "Dates");
    page.items(
        "List Bullet",
        &[
            "January 29: evening with music",
            "February 14: flea market in the hall",
            "March 6: opening of the garden",
        ],
    );
    page.line("heading 1", "Write to us");
    page.text("Do you have news for the next issue? Send it to news@example.com.");
    // The columns before a break that goes on in the same page get the same height.
    page.end();
    page.0.insert_section_break(SectionStart::Continuous);
}

fn invoice(page: &mut Writer) {
    page.look(&INK, ("Calibri", "Calibri"), "Simple");
    page.line("Title", "Invoice");
    page.table(
        "Plain Table 4",
        &[
            &[
                "Your Company\nStreet and number\nCity",
                &format!("Invoice 1001\n{}", date(0)),
            ],
            &[
                "For\nName of the customer\nStreet and number, City",
                &format!("To be paid until\n{}", date(30)),
            ],
        ],
        TableLook {
            first_row: false,
            first_column: false,
            no_row_bands: true,
            ..TableLook::default()
        },
    );
    page.text("");
    page.table(
        "Grid Table 4 Accent 1",
        &[
            &["What", "Number", "Price", "Total"],
            &["Advice, by the hour", "12", "90.00", "1,080.00"],
            &["Travel", "1", "145.00", "145.00"],
            &["Materials", "4", "32.50", "130.00"],
            &["Total", "", "", "1,355.00"],
        ],
        TableLook {
            last_row: true,
            first_column: false,
            ..TableLook::default()
        },
    );
    page.text("Please pay without deductions to the account below. Thank you for your order.");
    page.last(&plain().0, &gap(360, 160));
    page.text("Bank, account number, and the number of the invoice as the reference");
}

fn plan(page: &mut Writer) {
    page.look(&LEAF, ("Calibri Light", "Calibri"), "Stylish");
    page.line("Title", "Project Plan");
    page.line("Subtitle", "Name of the project");
    page.line("heading 1", "Goal");
    page.text("What is different when the project is done, and how everybody will know it.");
    page.line("heading 1", "Scope");
    page.line("heading 2", "Part of the project");
    page.items(
        "List Bullet",
        &["A result that can be handed over", "Another one"],
    );
    page.line("heading 2", "Not a part of it");
    page.items(
        "List Bullet",
        &["What people could expect, but will not get"],
    );
    page.line("heading 1", "Steps");
    page.table(
        "List Table 3 Accent 1",
        &[
            &["Step", "Begins", "Ends", "Responsible"],
            &["Plan", "January", "February", "Name"],
            &["Build", "February", "May", "Name"],
            &["Test", "May", "June", "Name"],
            &["Hand over", "June", "June", "Name"],
        ],
        TableLook::default(),
    );
    page.line("heading 1", "Risks");
    page.items(
        "List Number",
        &[
            "Something that can go wrong, and what will be done then",
            "Something that depends on other people",
        ],
    );
    page.page_numbers();
}
