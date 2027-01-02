//! Notes and comments, and links: `Comments`, `CommentsThreaded` and `Hyperlinks`.

use crate::excel::failed;
use crate::range::{range_argument, Range};
use crate::{listed, place_of, Book, Excel};
use ferroui_spreadsheet_core::edit::Entry;
use ferroui_spreadsheet_core::worksheet::{Comment as Note, Hyperlink as Link, ThreadEntry};
use ferroui_spreadsheet_core::{CellRef, Date, DateSystem, RangeRef, SheetId};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Collection, Fault, HostObject, Library, Object, Outcome, Value};
use std::cell::RefCell;
use std::rc::Rc;

/// `Worksheet.Comments` and `Worksheet.CommentsThreaded`
pub(crate) struct Comments {
    pub excel: Excel,
    pub book: Rc<dyn Book>,
    pub sheet: SheetId,
    pub is_threaded: bool,
}

impl HostObject for Comments {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", if self.is_threaded { "CommentsThreaded" } else { "Comments" })
    }
}

/// `Comment`, or an entry of a conversation: `CommentThreaded`
struct Comment {
    cell: Range,
    /// The entry of a conversation.
    entry: Option<usize>,
}

impl HostObject for Comment {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", if self.entry.is_some() { "CommentThreaded" } else { "Comment" })
    }
}

/// Gives a cell a note with a text, or none with an empty one.
pub(crate) fn set_note(range: &Range, cell: CellRef, text: &str) -> Outcome<()> {
    let (sheet, author) = (range.sheet, range.excel.host().user_name());
    range.excel.change(&range.book, |workbook| {
        let old = workbook.sheet(sheet).and_then(|sheet| sheet.comments.get(&cell)).cloned();
        let note = match old {
            _ if text.is_empty() => None,
            Some(old) => Some(Note { text: text.into(), ..old }),
            None => Some(Note {
                author: author.into(),
                text: text.into(),
                is_visible: false,
                bounds: None,
                thread: Vec::new(),
                is_resolved: false,
            }),
        };
        workbook.set_comment(sheet, cell, note)
    })
}

impl Comments {
    fn cells(&self) -> Outcome<Vec<CellRef>> {
        self.excel.read(&self.book, |workbook| {
            let comments = workbook.sheet(self.sheet).map(|sheet| sheet.comments.clone()).unwrap_or_default();
            comments.iter().filter(|(_, note)| note.thread.is_empty() != self.is_threaded).map(|(cell, _)| *cell).collect()
        })
    }

    fn comment(&self, cell: CellRef) -> Value {
        let cell = Range::new(&self.excel, &self.book, self.sheet, vec![RangeRef::cell(cell)]);
        Object::new(Comment { cell, entry: self.is_threaded.then_some(0) }).into()
    }
}

impl Comment {
    fn read<T>(&self, read: impl FnOnce(&Note) -> T) -> Outcome<T> {
        let cell = self.cell.corner()?;
        self.cell.read_sheet(|_, sheet| sheet.comments.get(&cell).map(read))?.ok_or_else(|| Fault::error(424))
    }

    fn change(&self, change: impl FnOnce(&mut Note)) -> Outcome<()> {
        let (cell, sheet) = (self.cell.corner()?, self.cell.sheet);
        let mut note = self.read(Note::clone)?;
        change(&mut note);
        self.cell.excel.change(&self.cell.book, |workbook| workbook.set_comment(sheet, cell, Some(note)))
    }

    fn entry(&self) -> Outcome<ThreadEntry> {
        let at = self.entry.unwrap_or(0);
        self.read(|note| note.thread.get(at).cloned())?.ok_or_else(|| Fault::error(424))
    }

    /// The comment of the next cell in the order of the worksheet, or the one before.
    fn beside(&self, is_next: bool) -> Outcome {
        let (excel, book, sheet) = (self.cell.excel.clone(), self.cell.book.clone(), self.cell.sheet);
        let all = Comments { excel, book, sheet, is_threaded: self.entry.is_some() };
        let (cells, own) = (all.cells()?, self.cell.corner()?);
        let at = cells.iter().position(|cell| *cell == own).ok_or_else(|| Fault::error(424))?;
        let found = if is_next { cells.get(at + 1) } else { at.checked_sub(1).and_then(|at| cells.get(at)) };
        Ok(found.map_or(Value::NOTHING, |cell| all.comment(*cell)))
    }

    /// `Text([Text], [Start], [Overwrite])`
    fn text(&self, call: &mut Call<'_>) -> Outcome {
        let old = match self.entry {
            Some(_) => self.entry()?.text.to_string(),
            None => self.read(|note| note.text.text.to_string())?,
        };
        if !call.has(0) {
            return Ok(Value::text(old));
        }
        let new = call.string(0)?;
        let text = if call.has(1) {
            let start = usize::try_from(call.long(1)? - 1).map_err(|_| Fault::argument())?;
            let before: String = old.chars().take(start).collect();
            let skipped = if call.flag_or(2, true)? { usize::MAX } else { start };
            let after: String = if skipped == usize::MAX { String::new() } else { old.chars().skip(start).collect() };
            format!("{before}{new}{after}")
        } else {
            new
        };
        let entry = self.entry;
        self.change(|note| match entry {
            Some(at) => {
                if let Some(entry) = note.thread.get_mut(at) {
                    entry.text = text.as_str().into();
                }
            }
            None => note.text = text.as_str().into(),
        })?;
        Ok(Value::text(text))
    }
}

fn add_comment(class: &mut ClassBuilder<'_, Comment>) {
    crate::common(class, |this| &this.cell.excel, |this| Object::new(this.cell.clone()));
    class
        .function("Text([Text], [Start], [Overwrite]) As String", |call, this| this.text(call))
        .function("Next As Object", |_, this| this.beside(true))
        .function("Previous As Object", |_, this| this.beside(false))
        .method("Delete", |_, this| {
            let (cell, sheet) = (this.cell.corner()?, this.cell.sheet);
            if let Some(at) = this.entry.filter(|at| *at > 0) {
                return this.change(|note| {
                    if at < note.thread.len() {
                        note.thread.remove(at);
                    }
                });
            }
            this.cell.excel.change(&this.cell.book, |workbook| workbook.set_comment(sheet, cell, None))
        });
}

// ---- links ----

/// `Hyperlinks`: those of a worksheet or of a range.
pub(crate) struct Hyperlinks {
    pub range: Range,
    pub is_sheet: bool,
}

impl HostObject for Hyperlinks {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Hyperlinks")
    }
}

/// `Hyperlink`
pub(crate) struct Hyperlink {
    range: Range,
    /// The link as it was read or written last.
    link: RefCell<Link>,
}

impl HostObject for Hyperlink {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Hyperlink")
    }
}

impl Hyperlinks {
    fn links(&self) -> Outcome<Vec<Link>> {
        let areas = self.range.areas()?;
        self.range.read_sheet(|_, sheet| {
            let is_in = |link: &&Link| areas.iter().any(|area| area.intersection(&link.range).is_some());
            sheet.hyperlinks.iter().filter(is_in).cloned().collect()
        })
    }

    fn link(&self, link: Link) -> Value {
        Object::new(Hyperlink { range: self.range.with(vec![link.range]), link: RefCell::new(link) }).into()
    }

    fn add(&self, call: &mut Call<'_>) -> Outcome {
        let anchor = range_argument(call, 0, &self.range.excel)?;
        let (range, sheet) = (anchor.only()?, anchor.sheet);
        let text = |call: &mut Call<'_>, at: usize| -> Outcome<Option<std::sync::Arc<str>>> {
            let text = call.optional_text(at)?;
            Ok(text.map(|text| text.to_str()).filter(|text| !text.is_empty()).map(Into::into))
        };
        let link =
            Link { range, target: text(call, 1)?, location: text(call, 2)?, tooltip: text(call, 3)?, display: text(call, 4)? };
        let now = anchor.excel.now();
        let is_empty = anchor.read_sheet(|_, sheet| sheet.cells.value(range.start).is_empty())?;
        let usual = link.target.clone().or_else(|| link.location.clone());
        let shown = link.display.clone().or_else(|| usual.filter(|_| is_empty));
        anchor.excel.change(&anchor.book, |workbook| {
            if let Some(text) = &shown {
                workbook.enter(sheet, &[RangeRef::cell(range.start)], range.start, Entry { text, now })?;
            }
            workbook.set_hyperlink(sheet, link.clone())?;
            // Links look like links.
            workbook.apply_named_style(sheet, &[range], "Hyperlink")
        })?;
        if shown.is_some() {
            anchor.note_change(call.machine)?;
        }
        Ok(Object::new(Hyperlink { range: anchor, link: RefCell::new(link) }).into())
    }
}

impl Hyperlink {
    fn change(&self, change: impl FnOnce(&mut Link)) -> Outcome<()> {
        let mut link = Link { range: self.range.only()?, ..self.link.borrow().clone() };
        change(&mut link);
        let sheet = self.range.sheet;
        self.range.excel.change(&self.range.book, |workbook| {
            workbook.remove_hyperlinks(sheet, &[link.range])?;
            workbook.set_hyperlink(sheet, link.clone())
        })?;
        *self.link.borrow_mut() = link;
        Ok(())
    }
}

pub(crate) fn add_to_range(class: &mut ClassBuilder<'_, Range>) {
    class
        .get("Comment As Comment", |_, this| {
            let cell = this.corner()?;
            let has_note = this.read_sheet(|_, sheet| sheet.comments.get(&cell).is_some_and(|note| note.thread.is_empty()))?;
            let cell = this.with(vec![RangeRef::cell(cell)]);
            Ok(if has_note { Object::new(Comment { cell, entry: None }).into() } else { Value::NOTHING })
        })
        .get("CommentThreaded As CommentThreaded", |_, this| {
            let cell = this.corner()?;
            let has_thread = this.read_sheet(|_, sheet| sheet.comments.get(&cell).is_some_and(|note| !note.thread.is_empty()))?;
            let cell = this.with(vec![RangeRef::cell(cell)]);
            Ok(if has_thread { Object::new(Comment { cell, entry: Some(0) }).into() } else { Value::NOTHING })
        })
        .function("AddComment([Text]) As Comment", |call, this| {
            let cell = this.corner()?;
            if this.read_sheet(|_, sheet| sheet.comments.contains_key(&cell))? {
                return Err(crate::range::undefined());
            }
            let text = match call.optional_text(0)? {
                Some(text) => text.to_str(),
                None => format!("{}:\n", this.excel.host().user_name()),
            };
            set_note(this, cell, if text.is_empty() { " " } else { &text })?;
            Ok(Object::new(Comment { cell: this.with(vec![RangeRef::cell(cell)]), entry: None }).into())
        })
        .function("AddCommentThreaded(Text As String) As CommentThreaded", |call, this| {
            let (cell, text) = (this.corner()?, call.string(0)?);
            if this.read_sheet(|_, sheet| sheet.comments.contains_key(&cell))? {
                return Err(crate::range::undefined());
            }
            let comment = Comment { cell: this.with(vec![RangeRef::cell(cell)]), entry: Some(0) };
            set_note(this, cell, &text)?;
            let entry = new_entry(this, &text, 0)?;
            comment.change(|note| note.thread.push(entry))?;
            Ok(Object::new(comment).into())
        })
        .get("Hyperlinks As Hyperlinks", |_, this| Ok(Object::new(Hyperlinks { range: this.clone(), is_sheet: false }).into()));
}

/// A new entry of a conversation.
fn new_entry(range: &Range, text: &str, number: usize) -> Outcome<ThreadEntry> {
    let (now, cell) = (range.excel.now(), range.corner()?);
    let seconds = (now.fract() * 86_400.0).round() as u32;
    let date = DateSystem::Date1900.date(now as i64).unwrap_or(Date { year: 1900, month: 1, day: 1 });
    let Date { year, month, day } = date;
    let (hour, minute, second) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    // A number that no other entry has: it is made of the time and the place.
    let place = (u64::from(range.sheet.0) << 48) ^ (u64::from(cell.row) << 20) ^ u64::from(cell.column);
    let id = format!(
        "{{{:08X}-{:04X}-4{:03X}-8{:03X}-{:012X}}}",
        (now * 100_000.0) as u64 & 0xFFFF_FFFF,
        seconds >> 2 & 0xFFFF,
        number & 0xFFF,
        cell.column & 0xFFF,
        place & 0xFFFF_FFFF_FFFF
    );
    Ok(ThreadEntry {
        id: id.into(),
        author: range.excel.host().user_name().into(),
        time: format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.00").into(),
        text: text.into(),
    })
}

/// The date of a time such as `2026-03-01T12:30:00.00`.
fn date_of(time: &str) -> f64 {
    let parts: Vec<i32> = time.split(['-', 'T', ':', '.']).map(|part| part.trim_end_matches('Z').parse().unwrap_or(0)).collect();
    let part = |at: usize| parts.get(at).copied().unwrap_or(0);
    let day = DateSystem::Date1900.day(part(0), part(1), part(2)).unwrap_or(0) as f64;
    day + f64::from(part(3) * 3600 + part(4) * 60 + part(5)) / 86_400.0
}

pub(crate) fn add(library: &mut Library) {
    for name in ["Comments", "CommentsThreaded"] {
        library.class::<Comments>(name, |class| {
            crate::common(class, |this| &this.excel, |this| this.excel.sheet_object(&this.book, this.sheet));
            class.get("Count As Long", |_, this| Ok(Value::Long(this.cells()?.len() as i32)));
            let item = |call: &mut Call<'_>, this: &Comments| {
                let cells = this.cells()?;
                let at = place_of(call, 0, cells.len(), |_| String::new())?;
                Ok(this.comment(cells[at]))
            };
            if name == "Comments" {
                class.function("Item(Index As Long) As Comment", item).is_default();
            } else {
                class.function("Item(Index As Long) As CommentThreaded", item).is_default();
            }
            class.items(|_, this| Ok(listed(this.cells()?.into_iter().map(|cell| this.comment(cell)).collect())));
        });
    }
    library.class::<Comment>("Comment", |class| {
        add_comment(class);
        class
            .get("Author As String", |_, this| Ok(Value::text(this.read(|note| note.author.to_string())?)))
            .get("Visible As Boolean", |_, this| Ok(Value::Boolean(this.read(|note| note.is_visible)?)))
            .set("Visible(Value As Boolean)", |call, this| {
                let is_visible = call.flag(0)?;
                this.change(|note| note.is_visible = is_visible)
            })
            .get("Shape As Shape", |_, this| Ok(Object::new(crate::shapes::note_shape(&this.cell)?).into()));
    });
    library.class::<Comment>("CommentThreaded", |class| {
        add_comment(class);
        class
            .get("Author As Object", |_, this| Ok(Value::text(&*this.entry()?.author)))
            .get("Date As Variant", |_, this| Ok(Value::Date(date_of(&this.entry()?.time))))
            .get("Resolved As Boolean", |_, this| Ok(Value::Boolean(this.read(|note| note.is_resolved)?)))
            .set("Resolved(Value As Boolean)", |call, this| {
                let is_resolved = call.flag(0)?;
                this.change(|note| note.is_resolved = is_resolved)
            })
            .function("AddReply([Text]) As CommentThreaded", |call, this| {
                let text = call.optional_text(0)?.map(|text| text.to_str()).unwrap_or_default();
                let entry = new_entry(&this.cell, &text, this.read(|note| note.thread.len())?)?;
                this.change(|note| note.thread.push(entry))?;
                let at = this.read(|note| note.thread.len() - 1)?;
                Ok(Object::new(Comment { cell: this.cell.clone(), entry: Some(at) }).into())
            })
            .get("Replies As Collection", |_, this| {
                let count = this.read(|note| note.thread.len())?;
                let reply = |at| Object::new(Comment { cell: this.cell.clone(), entry: Some(at) }).into();
                Ok(Object::new(Collection::of_values((1..count).map(reply))).into())
            });
    });
    library.class::<Hyperlinks>("Hyperlinks", |class| {
        crate::common(
            class,
            |this| &this.range.excel,
            |this| match this.is_sheet {
                true => this.range.excel.sheet_object(&this.range.book, this.range.sheet),
                false => Object::new(this.range.clone()),
            },
        );
        class
            .get("Count As Long", |_, this| Ok(Value::Long(this.links()?.len() as i32)))
            .get("Item(Index) As Hyperlink", |call, this| {
                let links = this.links()?;
                let at = place_of(call, 0, links.len(), |at| links[at].display.as_deref().unwrap_or_default().to_owned())?;
                Ok(this.link(links[at].clone()))
            })
            .is_default()
            .function(ADD_LINK, |call, this| this.add(call))
            .method("Delete", |_, this| {
                let (areas, sheet) = (this.range.areas()?, this.range.sheet);
                this.range.excel.change(&this.range.book, |workbook| workbook.remove_hyperlinks(sheet, &areas))
            })
            .items(|_, this| Ok(listed(this.links()?.into_iter().map(|link| this.link(link)).collect())));
    });
    library.class::<Hyperlink>("Hyperlink", |class| {
        crate::common(class, |this| &this.range.excel, |this| Object::new(this.range.clone()));
        add_link(class);
    });
}

const ADD_LINK: &str = "Add(Anchor As Object, Address As String, [SubAddress], [ScreenTip], [TextToDisplay]) As Object";

fn add_link(class: &mut ClassBuilder<'_, Hyperlink>) {
    fn text(text: &Option<std::sync::Arc<str>>) -> Value {
        Value::text(text.as_deref().unwrap_or_default())
    }
    fn given(call: &mut Call<'_>) -> Outcome<Option<std::sync::Arc<str>>> {
        let text = call.string(0)?;
        Ok((!text.is_empty()).then(|| text.into()))
    }
    class
        .get("Address As String", |_, this| Ok(text(&this.link.borrow().target)))
        .set("Address(Value As String)", |call, this| {
            let target = given(call)?;
            this.change(|link| link.target = target)
        })
        .get("SubAddress As String", |_, this| Ok(text(&this.link.borrow().location)))
        .set("SubAddress(Value As String)", |call, this| {
            let location = given(call)?;
            this.change(|link| link.location = location)
        })
        .get("ScreenTip As String", |_, this| Ok(text(&this.link.borrow().tooltip)))
        .set("ScreenTip(Value As String)", |call, this| {
            let tooltip = given(call)?;
            this.change(|link| link.tooltip = tooltip)
        })
        .get("EmailSubject As String", |_, this| {
            let link = this.link.borrow();
            let query = link.target.as_deref().and_then(|target| target.strip_prefix("mailto:")?.split_once('?'));
            let subject = query.and_then(|(_, query)| query.split('&').find_map(|part| part.strip_prefix("subject=")));
            Ok(Value::text(subject.unwrap_or_default().replace("%20", " ").replace("%26", "&")))
        })
        .set("EmailSubject(Value As String)", |call, this| {
            let subject = call.string(0)?.replace('&', "%26").replace(' ', "%20");
            this.change(|link| {
                let target = link.target.as_deref().unwrap_or("mailto:");
                let address = target.split('?').next().unwrap_or(target);
                link.target =
                    Some(if subject.is_empty() { address.into() } else { format!("{address}?subject={subject}").into() });
            })
        })
        .get("TextToDisplay As String", |_, this| {
            let cell = this.range.corner()?;
            Ok(Value::text(this.range.read(|workbook| workbook.shown_text(this.range.sheet, cell))?))
        })
        .set("TextToDisplay(Value As String)", |call, this| {
            let value = call.argument(0).clone();
            this.range.with(vec![RangeRef::cell(this.range.corner()?)]).write(call.machine, &value)
        })
        .get("Name As String", |_, this| {
            let cell = this.range.corner()?;
            Ok(Value::text(this.range.read(|workbook| workbook.shown_text(this.range.sheet, cell))?))
        })
        .is_default()
        .get("Range As Range", |_, this| Ok(Object::new(this.range.clone()).into()))
        .get("Type As Long", |_, _| Ok(Value::Long(0)))
        .method("Delete", |_, this| {
            let (areas, sheet) = (this.range.areas()?, this.range.sheet);
            this.range.excel.change(&this.range.book, |workbook| workbook.remove_hyperlinks(sheet, &areas))
        })
        .method("Follow([NewWindow], [AddHistory], [ExtraInfo], [Method], [HeaderInfo])", |call, this| {
            let link = this.link.borrow().clone();
            crate::workbook::follow_link(call.machine, &this.range.excel, &this.range.book, &link)
        });
}

/// Raised where a place of a link is not there.
pub(crate) fn no_place() -> Fault {
    failed("Reference isn't valid.")
}
