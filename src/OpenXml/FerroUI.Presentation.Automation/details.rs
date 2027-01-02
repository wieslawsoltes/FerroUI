//! What a presentation and its slides have besides shapes: tags, comments, headers and footers,
//! sections, guides, fonts, options for printing and the properties of the file.

use crate::place::{DeckPlace, SheetKey, SheetPlace};
use crate::powerpoint::{failed, not_found, out_of_range};
use crate::shapes::Shape;
use crate::{
    application, common, count, emu, host_object, keep, listed, place_of, points, presentations, slides, state, Member,
    PowerPoint, LIBRARY,
};
use ferroui_drawingml::color::{ColorMap, DrawingColor};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::{ShapeProperties, ShapeStyle};
use ferroui_drawingml::text::TextBody;
use ferroui_drawingml::theme::Theme;
use ferroui_openxml::properties::{CoreProperties, CustomValue};
use ferroui_presentation::edit::{FooterDate, Footers, PaperFooters};
use ferroui_presentation::model::{
    Comment as Note, CommentAuthor, CustomShow, Guide as GuideLine, PlaceholderKind, Presentation, SheetRef, TagOwner,
};
use ferroui_visualbasic_host::drawing::{ColorFormat, DrawnObject};
use ferroui_visualbasic_host::PropertyStore;
use ferroui_visualbasic_runtime::{format_value, Call, CallKind, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;

/// An object that belongs to a presentation.
macro_rules! of_deck {
    ($($(#[$meta:meta])* $type:ident $name:literal;)*) => {
        $(
            $(#[$meta])*
            #[derive(Clone)]
            struct $type(DeckPlace);
            host_object!($type, $name, |this, other| this.0.is(&other.0));

            impl Member for $type {
                fn app(&self) -> &PowerPoint {
                    &self.0.app
                }

                fn parent(&self) -> Object {
                    presentations::object(&self.0)
                }
            }
        )*
    };
}
of_deck! {
    SectionProperties "SectionProperties";
    Guides "Guides";
    Fonts "Fonts";
    PrintOptions "PrintOptions";
    PrintRanges "PrintRanges";
}

/// What has tags.
#[derive(Clone)]
pub(crate) enum TagsOf {
    Presentation,
    Sheet(SheetKey),
    Shape(SheetKey, u32),
}

/// `Tags`
struct Tags(DeckPlace, TagsOf);
host_object!(Tags, "Tags");

impl Member for Tags {
    fn app(&self) -> &PowerPoint {
        &self.0.app
    }

    fn parent(&self) -> Object {
        match &self.1 {
            TagsOf::Presentation => presentations::object(&self.0),
            TagsOf::Sheet(key) => slides::sheet_object(&self.0.sheet(key.clone())),
            TagsOf::Shape(key, id) => Object::new(Shape::new(&self.0.sheet(key.clone()), *id)),
        }
    }
}

pub(crate) fn tags(deck: &DeckPlace, of: TagsOf) -> Object {
    Object::new(Tags(deck.clone(), of))
}

impl Tags {
    fn owner(&self, document: &Presentation) -> Outcome<TagOwner> {
        let find =
            |key: &SheetKey| key.find(document).ok_or_else(|| failed("Tags (unknown member) : Object does not exist."));
        Ok(match &self.1 {
            TagsOf::Presentation => TagOwner::Presentation,
            TagsOf::Sheet(key) => TagOwner::Sheet(find(key)?),
            TagsOf::Shape(key, id) => TagOwner::Shape(find(key)?, *id),
        })
    }

    fn all(&self) -> Outcome<Vec<(String, String)>> {
        self.0.read(|document| Ok(document.tags(self.owner(document)?)))?
    }

    fn change(&self, change: impl FnOnce(&mut Vec<(String, String)>)) -> Outcome<()> {
        let mut tags = self.all()?;
        change(&mut tags);
        self.0.change(|document| {
            let owner = self.owner(document)?;
            document.set_tags(owner, &tags);
            Ok(())
        })
    }
}

fn add_tags(library: &mut Library) {
    fn one(call: &mut Call<'_>, this: &Tags) -> Outcome<(String, String)> {
        let (index, mut all) = (call.long(0)?, this.all()?);
        let at = usize::try_from(index - 1).ok().filter(|at| *at < all.len());
        Ok(all.swap_remove(at.ok_or_else(|| out_of_range("Tags", index, all.len()))?))
    }
    library.class::<Tags>("Tags", |class| {
        common(class);
        class
            .function("Item(Name As String) As String", |call, this| {
                // A tag that is not there is an empty text.
                let name = call.string(0)?;
                let found = this.all()?.into_iter().find(|own| own.0.eq_ignore_ascii_case(&name));
                Ok(Value::text(found.map(|own| own.1).unwrap_or_default()))
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(this.all()?.len())))
            .function("Name(Index As Long) As String", |call, this| Ok(Value::text(one(call, this)?.0)))
            .function("Value(Index As Long) As String", |call, this| Ok(Value::text(one(call, this)?.1)))
            .method("Add(Name As String, Value As String)", |call, this| {
                let (name, value) = (call.string(0)?.to_uppercase(), call.string(1)?);
                if name.is_empty() {
                    return Err(Fault::argument());
                }
                this.change(|all| match all.iter_mut().find(|own| own.0.eq_ignore_ascii_case(&name)) {
                    Some(own) => own.1 = value,
                    None => all.push((name, value)),
                })
            })
            .method("Delete(Name As String)", |call, this| {
                let name = call.string(0)?;
                this.change(|all| all.retain(|own| !own.0.eq_ignore_ascii_case(&name)))
            })
            .items(|_, this| Ok(listed(this.all()?.into_iter().map(|own| Value::text(own.1)).collect())));
    });
}

/// `Comments`: those of a slide, or the answers to one.
struct Comments(SheetPlace, Option<String>);
host_object!(Comments, "Comments");

/// `Comment`, by its place and its number in the file.
struct Comment(SheetPlace, String);
host_object!(Comment, "Comment", |this, other| this.1 == other.1 && this.0.is(&other.0));

impl Member for Comments {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        match &self.1 {
            Some(id) => Object::new(Comment(self.0.clone(), id.clone())),
            None => slides::sheet_object(&self.0),
        }
    }
}

impl Member for Comment {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        slides::sheet_object(&self.0)
    }
}

pub(crate) fn comments(place: &SheetPlace) -> Object {
    Object::new(Comments(place.clone(), None))
}

impl Comments {
    fn all(&self) -> Outcome<Vec<Note>> {
        let slide = self.0.slide()?;
        let all = self.0.deck.read(|document| document.comments(slide))?;
        Ok(match &self.1 {
            Some(id) => all.into_iter().find(|own| *own.id == **id).map(|own| own.replies).unwrap_or_default(),
            None => all,
        })
    }

    fn one(&self, id: &str) -> Object {
        Object::new(Comment(self.0.clone(), id.to_owned()))
    }

    fn add(&self, at: (f64, f64), author: &str, initials: &str, text: &str) -> Outcome {
        let old: Vec<String> = self.all()?.iter().map(|own| own.id.to_string()).collect();
        self.0.with_selected(&[], |editor| match &self.1 {
            Some(id) => editor.reply_to_comment(id, author, initials, text),
            None => editor.add_comment(author, initials, text),
        })?;
        let new = self.all()?.into_iter().find(|own| !old.iter().any(|old| **old == *own.id));
        let id = new.ok_or_else(|| failed("Comments.Add : Invalid request."))?.id;
        if self.1.is_none() {
            let slide = self.0.slide()?;
            self.0.deck.change(|document| {
                let mut all = document.comments(slide);
                if let Some(own) = all.iter_mut().find(|own| own.id == id) {
                    own.position = Some((emu(at.0).max(0), emu(at.1).max(0)));
                }
                document.set_comments(slide, &all);
                Ok(())
            })?;
        }
        Ok(self.one(&id).into())
    }
}

impl Comment {
    fn get(&self) -> Outcome<Note> {
        let slide = self.0.slide()?;
        let all = self.0.deck.read(|document| document.comments(slide))?;
        let mut all = all.into_iter().flat_map(|own| {
            let replies = own.replies.clone();
            std::iter::once(own).chain(replies)
        });
        all.find(|own| *own.id == *self.1).ok_or_else(|| failed("Comment (unknown member) : Object does not exist."))
    }

    fn author(&self) -> Outcome<CommentAuthor> {
        let id = self.get()?.author;
        let authors = self.0.deck.read(|document| document.comment_authors())?;
        Ok(authors.into_iter().find(|own| own.id == id).unwrap_or_default())
    }
}

fn add_comments(library: &mut Library) {
    library.class::<Comments>("Comments", |class| {
        common(class);
        class
            .function("Item(Index As Long) As Comment", |call, this| {
                let (index, all) = (call.long(0)?, this.all()?);
                let own = usize::try_from(index - 1).ok().and_then(|at| all.get(at));
                Ok(this.one(&own.ok_or_else(|| out_of_range("Comments", index, all.len()))?.id).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(this.all()?.len())))
            .function(
                "Add(Left As Single, Top As Single, Author As String, AuthorInitials As String, Text As String) As Comment",
                |call, this| {
                    let at = (call.number(0)?, call.number(1)?);
                    this.add(at, &call.string(2)?, &call.string(3)?, &call.string(4)?)
                },
            )
            .function(
                "Add2(Left As Single, Top As Single, Author As String, AuthorInitials As String, Text As String, \
                 ProviderID As String, UserID As String) As Comment",
                |call, this| {
                    let at = (call.number(0)?, call.number(1)?);
                    this.add(at, &call.string(2)?, &call.string(3)?, &call.string(4)?)
                },
            )
            .items(|_, this| Ok(listed(this.all()?.iter().map(|own| this.one(&own.id).into()).collect())));
    });
    library.class::<Comment>("Comment", |class| {
        fn corner(this: &Comment) -> Outcome<(i64, i64)> {
            Ok(this.get()?.position.unwrap_or_default())
        }
        common(class);
        class
            .get("Author As String", |_, this| Ok(Value::text(this.author()?.name)))
            .get("AuthorInitials As String", |_, this| Ok(Value::text(this.author()?.initials)))
            .get("AuthorIndex As Long", |_, this| {
                // The comments of each author are counted from 1.
                let (slide, own) = (this.0.slide()?, this.get()?);
                let all = this.0.deck.read(|document| document.comments(slide))?;
                let at = all.iter().filter(|other| other.author == own.author).position(|other| other.id == own.id);
                Ok(count(at.map_or(1, |at| at + 1)))
            })
            .get("Text As String", |_, this| Ok(Value::text(this.get()?.text.text())))
            .get("DateTime As Date", |_, this| Ok(date_of(&this.get()?.created)))
            .get("Left As Single", |_, this| Ok(points(corner(this)?.0)))
            .get("Top As Single", |_, this| Ok(points(corner(this)?.1)))
            .get(
                "Replies As Comments",
                |_, this| Ok(Object::new(Comments(this.0.clone(), Some(this.1.clone()))).into()),
            )
            .get("ProviderID As String", |_, this| {
                Ok(Value::text(this.author()?.provider.map(|own| own.to_string()).unwrap_or_default()))
            })
            .get("UserID As String", |_, this| {
                Ok(Value::text(this.author()?.user.map(|own| own.to_string()).unwrap_or_default()))
            })
            .get("TimeZoneBias As Long", |_, _| Ok(Value::Long(0)))
            .method("Delete", |_, this| this.0.with_selected(&[], |editor| editor.delete_comment(&this.1)).map(drop));
        keep(class, &[("Collapsed", "MsoTriState", 0)]);
    });
}

/// A time of a file as a date of a macro; an empty value where there is none.
fn date_of(text: &str) -> Value {
    let end = text.find(['.', 'Z', '+']).unwrap_or(text.len());
    Value::text(text[..end].replace('T', " ")).to_date(1900).map_or(Value::Empty, Value::Date)
}

/// A date of a macro as a time of a file.
fn time_of(value: &Value) -> Outcome<String> {
    let date = Value::Date(value.to_date(1900)?);
    Ok(format!("{}T{}Z", format_value(&date, "yyyy-mm-dd")?, format_value(&date, "hh:nn:ss")?))
}

/// `HeadersFooters`
struct HeadersFooters(SheetPlace);
host_object!(HeadersFooters, "HeadersFooters");

/// `HeaderFooter`: one of them.
struct HeaderFooter(SheetPlace, PlaceholderKind);
host_object!(HeaderFooter, "HeaderFooter");

impl Member for HeadersFooters {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        slides::sheet_object(&self.0)
    }
}

impl Member for HeaderFooter {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        headers(&self.0)
    }
}

pub(crate) fn headers(place: &SheetPlace) -> Object {
    Object::new(HeadersFooters(place.clone()))
}

/// The kind of a date that changes with the day, for a number of `PpDateTimeFormat`.
fn date_kind(format: i32) -> String {
    format!("datetime{format}")
}

impl HeaderFooter {
    /// What stands there: a text, a date, or the number.
    fn get(&self) -> Outcome<Option<FooterDate>> {
        let paper = matches!(self.0.view()?, SheetRef::NotesMaster | SheetRef::HandoutMaster | SheetRef::Notes(_));
        let kind = self.1;
        self.0.look(|editor| {
            let fixed = |text: String| FooterDate::Fixed(text);
            if paper {
                let own = editor.paper_footers();
                return match kind {
                    PlaceholderKind::Date => own.date,
                    PlaceholderKind::Header => own.header.map(fixed),
                    PlaceholderKind::Footer => own.footer.map(fixed),
                    _ => own.has_number.then(|| fixed(String::new())),
                };
            }
            let own = editor.footers();
            match kind {
                PlaceholderKind::Date => own.date,
                PlaceholderKind::Footer => own.footer.map(fixed),
                PlaceholderKind::Header => None,
                _ => own.has_number.then(|| fixed(String::new())),
            }
        })
    }

    fn set(&self, new: Option<FooterDate>) -> Outcome<()> {
        let (kind, view) = (self.1, self.0.view()?);
        let text = new.as_ref().map(|new| match new {
            FooterDate::Today(text) | FooterDate::Fixed(text) => text.clone(),
        });
        if matches!(view, SheetRef::NotesMaster | SheetRef::HandoutMaster | SheetRef::Notes(_)) {
            return self.0.with_selected(&[], |editor| {
                let mut own: PaperFooters = editor.paper_footers();
                match kind {
                    PlaceholderKind::Date => own.date = new,
                    PlaceholderKind::Header => own.header = text,
                    PlaceholderKind::Footer => own.footer = text,
                    _ => own.has_number = new.is_some(),
                }
                editor.set_paper_footers(&own);
            });
        }
        // A master has them for all its slides, which a macro means then.
        let slides: Vec<usize> = match view {
            SheetRef::Slide(slide) => vec![slide],
            _ => self.0.deck.read(|document| {
                let master = match view {
                    SheetRef::Master(master) | SheetRef::Layout(master, _) => master,
                    _ => 0,
                };
                let of = |slide: &usize| document.layout_of(&document.slide(*slide)).is_some_and(|own| own.0 == master);
                (0..document.slide_count()).filter(of).collect()
            })?,
        };
        if slides.is_empty() {
            return Ok(());
        }
        self.0.deck.edit(|editor| {
            editor.on_slides(&slides, |editor| {
                let mut own: Footers = editor.footers();
                match kind {
                    PlaceholderKind::Date => own.date = new,
                    PlaceholderKind::Footer => own.footer = text,
                    PlaceholderKind::Header => {}
                    _ => own.has_number = new.is_some(),
                }
                editor.set_footers(&own, false);
            });
        })
    }
}

fn add_headers(library: &mut Library) {
    library.class::<HeadersFooters>("HeadersFooters", |class| {
        common(class);
        for (name, kind) in [
            ("DateAndTime", PlaceholderKind::Date),
            ("SlideNumber", PlaceholderKind::SlideNumber),
            ("Header", PlaceholderKind::Header),
            ("Footer", PlaceholderKind::Footer),
        ] {
            class.member(CallKind::Get, format!("{name} As HeaderFooter"), move |call| {
                let place = crate::this::<HeadersFooters>(call)?.0.clone();
                let on_paper =
                    matches!(place.view()?, SheetRef::NotesMaster | SheetRef::HandoutMaster | SheetRef::Notes(_));
                if kind == PlaceholderKind::Header && !on_paper {
                    return Err(failed("HeadersFooters.Header : Invalid request.  Slides have no header."));
                }
                Ok(Object::new(HeaderFooter(place, kind)).into())
            });
        }
        class.method("Clear", |_, this| {
            for kind in
                [PlaceholderKind::Date, PlaceholderKind::SlideNumber, PlaceholderKind::Header, PlaceholderKind::Footer]
            {
                let one = HeaderFooter(this.0.clone(), kind);
                if one.get()?.is_some() {
                    one.set(None)?;
                }
            }
            Ok(())
        });
        keep(class, &[("DisplayOnTitleSlide", "MsoTriState", -1)]);
    });
    library.class::<HeaderFooter>("HeaderFooter", |class| {
        common(class);
        class
            .get("Visible As MsoTriState", |_, this| Ok(state(this.get()?.is_some())))
            .set("Visible(Value As MsoTriState)", |call, this| {
                let old = this.get()?;
                let is_visible = crate::flag(call, 0, || Ok(old.is_some()))?;
                if is_visible == old.is_some() {
                    return Ok(());
                }
                let usual = match this.1 {
                    PlaceholderKind::Date => FooterDate::Today(date_kind(1)),
                    _ => FooterDate::Fixed(String::new()),
                };
                this.set(is_visible.then_some(usual))
            })
            .get("Text As String", |_, this| match this.get()? {
                Some(FooterDate::Fixed(text)) => Ok(Value::text(text)),
                _ => Ok(Value::text("")),
            })
            .set("Text(Value As String)", |call, this| {
                let text = call.string(0)?;
                this.set(Some(FooterDate::Fixed(text)))
            })
            .get("UseFormat As MsoTriState", |_, this| Ok(state(matches!(this.get()?, Some(FooterDate::Today(_))))))
            .set("UseFormat(Value As MsoTriState)", |call, this| {
                let uses = call.flag(0)?;
                match this.get()? {
                    Some(FooterDate::Fixed(_)) if uses => this.set(Some(FooterDate::Today(date_kind(1)))),
                    Some(FooterDate::Today(_)) if !uses => this.set(Some(FooterDate::Fixed(String::new()))),
                    _ => Ok(()),
                }
            })
            .get("Format As PpDateTimeFormat", |_, this| {
                let Some(FooterDate::Today(kind)) = this.get()? else {
                    return Err(failed("HeaderFooter.Format : Invalid request.  The date is a fixed text."));
                };
                Ok(Value::Long(kind.trim_start_matches(|sign: char| !sign.is_ascii_digit()).parse().unwrap_or(1)))
            })
            .set("Format(Value As PpDateTimeFormat)", |call, this| {
                let format = call.long(0)?;
                if !(1..=13).contains(&format) {
                    return Err(Fault::argument());
                }
                this.set(Some(FooterDate::Today(date_kind(format))))
            });
    });
}

pub(crate) fn sections(deck: &DeckPlace) -> Object {
    Object::new(SectionProperties(deck.clone()))
}

impl SectionProperties {
    fn place(&self, call: &mut Call<'_>) -> Outcome<usize> {
        let (index, count) = (call.long(0)?, self.0.read(|document| document.sections().len())?);
        let at = usize::try_from(index - 1).ok().filter(|at| *at < count);
        at.ok_or_else(|| out_of_range("SectionProperties", index, count))
    }

    /// The number of a section that is new.
    fn place_of_new(&self, old: &[String]) -> Outcome {
        let all = self.0.read(|document| document.sections())?;
        Ok(count(all.iter().position(|own| !old.iter().any(|id| **id == *own.id.as_str())).map_or(0, |at| at + 1)))
    }

    fn ids(&self) -> Outcome<Vec<String>> {
        self.0.read(|document| document.sections().iter().map(|own| own.id.to_string()).collect())
    }
}

fn add_sections(library: &mut Library) {
    library.class::<SectionProperties>("SectionProperties", |class| {
        common(class);
        class
            .get("Count As Long", |_, this| Ok(count(this.0.read(|document| document.sections().len())?)))
            .function("Name(sectionIndex As Long) As String", |call, this| {
                let at = this.place(call)?;
                Ok(Value::text(this.0.read(|document| document.sections()[at].name.clone())?))
            })
            .function("SectionID(sectionIndex As Long) As String", |call, this| {
                let at = this.place(call)?;
                Ok(Value::text(this.0.read(|document| document.sections()[at].id.to_string())?))
            })
            .function("FirstSlide(sectionIndex As Long) As Long", |call, this| {
                let at = this.place(call)?;
                let first = this
                    .0
                    .read(|document| document.sections()[at].slides.first().and_then(|id| document.index_of(*id)))?;
                Ok(Value::Long(first.map_or(-1, |slide| slide as i32 + 1)))
            })
            .function("SlidesCount(sectionIndex As Long) As Long", |call, this| {
                let at = this.place(call)?;
                Ok(count(this.0.read(|document| document.sections()[at].slides.len())?))
            })
            .method("Rename(sectionIndex As Long, sectionName As String)", |call, this| {
                let (at, name) = (this.place(call)?, call.string(1)?);
                this.0.edit(|editor| editor.rename_section(at, &name)).map(drop)
            })
            .method("Delete(sectionIndex As Long, deleteSlides As Boolean)", |call, this| {
                let (at, with_slides) = (this.place(call)?, call.flag(1)?);
                this.0.edit(|editor| editor.remove_section(at, with_slides)).map(drop)
            })
            .method("Move(sectionIndex As Long, toPos As Long)", |call, this| {
                let (mut at, count) = (this.place(call)?, this.ids()?.len());
                let to =
                    usize::try_from(call.long(1)? - 1).ok().filter(|to| *to < count).ok_or_else(Fault::argument)?;
                this.0.edit(|editor| {
                    while at != to {
                        let is_down = at < to;
                        if !editor.move_section(at, is_down) {
                            break;
                        }
                        at = if is_down { at + 1 } else { at - 1 };
                    }
                })
            })
            .function("AddBeforeSlide(SlideIndex As Long, sectionName As String) As Long", |call, this| {
                let (slide, name, old) = (call.long(0)?, call.string(1)?, this.ids()?);
                let count = this.0.slide_count()?;
                let at = usize::try_from(slide - 1).ok().filter(|at| *at < count);
                let at = at.ok_or_else(|| out_of_range("SectionProperties", slide, count))?;
                this.0.edit(|editor| editor.add_section(at, &name))?;
                this.place_of_new(&old)
            })
            .function("AddSection(sectionIndex As Long, [sectionName]) As Long", |call, this| {
                let (index, name, old) = (call.long(0)?, call.optional_text(1)?, this.ids()?);
                let at = usize::try_from(index - 1).ok().filter(|at| *at <= old.len());
                let at = at.ok_or_else(|| out_of_range("SectionProperties", index, old.len() + 1))?;
                let name = name.unwrap_or_else(|| "Untitled Section".into());
                // The new section has no slides; the first one of all takes them all.
                this.0.change(|document| {
                    document.insert_section(at, &name.to_str());
                    Ok(())
                })?;
                this.place_of_new(&old)
            });
    });
}

/// `Guide`, by its place.
#[derive(Clone)]
struct Guide(DeckPlace, usize);
host_object!(Guide, "Guide", |this, other| this.1 == other.1 && this.0.is(&other.0));

impl Member for Guide {
    fn app(&self) -> &PowerPoint {
        &self.0.app
    }

    fn parent(&self) -> Object {
        guides(&self.0)
    }
}

pub(crate) fn guides(deck: &DeckPlace) -> Object {
    Object::new(Guides(deck.clone()))
}

impl Guide {
    fn get(&self) -> Outcome<GuideLine> {
        let own = self.0.read(|document| document.guides().get(self.1).cloned())?;
        own.ok_or_else(|| failed("Guide (unknown member) : Object does not exist."))
    }

    fn change(&self, change: impl FnOnce(&mut GuideLine)) -> Outcome<()> {
        let mut all = self.0.read(|document| document.guides())?;
        let own = all.get_mut(self.1).ok_or_else(|| failed("Guide (unknown member) : Object does not exist."))?;
        change(own);
        self.0.edit(|editor| editor.set_guides(&all)).map(drop)
    }
}

/// For the color of a guide, which is the color of a line.
impl DrawnObject for Guide {
    fn library(&self) -> &'static str {
        LIBRARY
    }

    fn application(&self) -> Object {
        application::object(&self.0.app)
    }

    fn parent(&self) -> Object {
        Object::new(self.clone())
    }

    fn theme(&self) -> Outcome<(Rc<Theme>, ColorMap)> {
        self.0.theme()
    }

    fn properties(&self) -> Outcome<(ShapeProperties, Option<ShapeStyle>)> {
        let color = self.get()?.color.unwrap_or_else(|| DrawingColor::rgb(0xF2_6B43));
        Ok((ShapeProperties { fill: Some(Fill::Solid(color)), ..ShapeProperties::default() }, None))
    }

    fn change(&self, change: &mut dyn FnMut(&mut ShapeProperties)) -> Outcome<()> {
        let (mut own, _) = DrawnObject::properties(self)?;
        change(&mut own);
        let Some(Fill::Solid(color)) = own.fill else { return Ok(()) };
        Guide::change(self, |own| own.color = Some(color))
    }
}

fn add_guides(library: &mut Library) {
    library.class::<Guides>("Guides", |class| {
        fn all(this: &Guides) -> Outcome<Vec<GuideLine>> {
            this.0.read(|document| document.guides())
        }
        common(class);
        class
            .function("Item(Index As Long) As Guide", |call, this| {
                let (index, all) = (call.long(0)?, all(this)?.len());
                let at = usize::try_from(index - 1).ok().filter(|at| *at < all);
                Ok(Object::new(Guide(this.0.clone(), at.ok_or_else(|| out_of_range("Guides", index, all))?)).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(all(this)?.len())))
            .function("Add(Orientation As PpGuideOrientation, Position As Single) As Guide", |call, this| {
                let is_horizontal = match call.long(0)? {
                    1 => true,
                    2 => false,
                    _ => return Err(Fault::argument()),
                };
                let (position, mut all) = (emu(call.number(1)?), all(this)?);
                all.push(GuideLine { is_horizontal, position, color: None });
                this.0.edit(|editor| editor.set_guides(&all))?;
                Ok(Object::new(Guide(this.0.clone(), all.len() - 1)).into())
            })
            .items(|_, this| {
                let all = 0..all(this)?.len();
                Ok(listed(all.map(|at| Object::new(Guide(this.0.clone(), at)).into()).collect()))
            });
    });
    library.class::<Guide>("Guide", |class| {
        common(class);
        class
            .get("Orientation As PpGuideOrientation", |_, this| {
                Ok(Value::Long(if this.get()?.is_horizontal { 1 } else { 2 }))
            })
            .get("Position As Single", |_, this| Ok(points(this.get()?.position)))
            .set("Position(Value As Single)", |call, this| {
                let position = emu(call.number(0)?);
                Guide::change(this, |own| own.position = position)
            })
            .get("Color As ColorFormat", |_, this| {
                let of: Rc<dyn DrawnObject> = Rc::new(this.clone());
                let color = ColorFormat::new(
                    &of,
                    |own| match own.properties()?.0.fill {
                        Some(Fill::Solid(color)) => Ok(Some(color)),
                        _ => Ok(None),
                    },
                    |own, color| own.change(&mut |look| look.fill = Some(Fill::Solid(color.clone()))),
                );
                Ok(Object::new(color).into())
            })
            .method("Delete", |_, this| {
                let mut all = this.0.read(|document| document.guides())?;
                if this.1 < all.len() {
                    all.remove(this.1);
                }
                this.0.edit(|editor| editor.set_guides(&all)).map(drop)
            });
    });
}

/// `Font` of the list of fonts: only its name.
struct UsedFont(DeckPlace, String);

impl HostObject for UsedFont {
    fn class(&self) -> (&'static str, &'static str) {
        (LIBRARY, "UsedFont")
    }

    fn is_also(&self, class: &str) -> bool {
        class == "Font"
    }
}

impl Member for UsedFont {
    fn app(&self) -> &PowerPoint {
        &self.0.app
    }

    fn parent(&self) -> Object {
        fonts(&self.0)
    }
}

pub(crate) fn fonts(deck: &DeckPlace) -> Object {
    Object::new(Fonts(deck.clone()))
}

fn add_fonts(library: &mut Library) {
    library.class::<Fonts>("Fonts", |class| {
        fn names(this: &Fonts) -> Outcome<Vec<String>> {
            this.0.editor(|editor| editor.used_fonts())
        }
        common(class);
        class
            .function("Item(Index) As Object", |call, this| {
                let names = names(this)?;
                let at = place_of(call, 0, "Fonts", names.len(), |at| names[at].clone())?;
                Ok(Object::new(UsedFont(this.0.clone(), names[at].clone())).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(names(this)?.len())))
            .method("Replace(Original As String, Replacement As String)", |call, this| {
                let (old, new) = (call.string(0)?, call.string(1)?);
                if !names(this)?.iter().any(|name| name.eq_ignore_ascii_case(&old)) {
                    return Err(not_found("Fonts", &old));
                }
                this.0.edit(|editor| editor.replace_font(&old, &new)).map(drop)
            })
            .items(|_, this| {
                let one = |name| Object::new(UsedFont(this.0.clone(), name)).into();
                Ok(listed(names(this)?.into_iter().map(one).collect()))
            });
    });
    library.class::<UsedFont>("UsedFont", |class| {
        common(class);
        class
            .get("Name As String", |_, this| Ok(Value::text(&*this.1)))
            .get("Embeddable As MsoTriState", |_, _| Ok(state(false)))
            .get("Embedded As MsoTriState", |_, _| Ok(state(false)));
    });
}

pub(crate) fn print_options(deck: &DeckPlace) -> Object {
    Object::new(PrintOptions(deck.clone()))
}

/// `PrintRange`
struct PrintRange(DeckPlace, usize);
host_object!(PrintRange, "PrintRange");

impl Member for PrintRange {
    fn app(&self) -> &PowerPoint {
        &self.0.app
    }

    fn parent(&self) -> Object {
        Object::new(PrintRanges(self.0.clone()))
    }
}

/// What the options of a presentation say about printing.
impl PrintOptions {
    fn kept(&self, name: &str) -> Option<Value> {
        let key = format!("{}.{name}", std::any::type_name::<Self>());
        self.0.app.0.kept.borrow().get(&key).cloned()
    }

    fn number(&self, name: &str, usual: i32) -> i32 {
        self.kept(name).and_then(|value| value.to_i32().ok()).unwrap_or(usual)
    }
}

/// How much is printed when a macro does not say it itself.
pub(crate) struct PrintChoice {
    pub output: i32,
    pub copies: i32,
    pub is_collated: bool,
    pub with_hidden: bool,
    /// The slides from 0.
    pub slides: Vec<usize>,
}

pub(crate) fn print_choice(deck: &DeckPlace) -> Outcome<PrintChoice> {
    let options = PrintOptions(deck.clone());
    let all = deck.slide_count()?;
    let slides = match options.number("RangeType", 1) {
        // What is selected, and the slide that is shown.
        2 => deck.editor(|editor| editor.chosen_slides())?,
        3 => deck.editor(|editor| editor.slide().into_iter().collect())?,
        4 => {
            let ranges = deck.app.0.print_ranges.borrow();
            let of_deck = ranges.iter().filter(|range| range.0 == deck.deck.id());
            of_deck.flat_map(|(_, first, last)| *first..=*last).filter(|slide| *slide < all).collect()
        }
        5 => {
            let name = options.kept("SlideShowName").map(|name| name.to_str()).transpose()?.unwrap_or_default();
            let of_show = |document: &Presentation, show: &CustomShow| -> Vec<usize> {
                let find = |uri: &std::sync::Arc<str>| (0..all).find(|at| document.slide(*at).uri == *uri);
                show.slides.iter().filter_map(find).collect()
            };
            deck.read(|document| {
                let shows = document.custom_shows();
                let show = shows.iter().find(|show| show.name.eq_ignore_ascii_case(&name));
                show.map(|show| of_show(document, show)).unwrap_or_default()
            })?
        }
        _ => (0..all).collect(),
    };
    Ok(PrintChoice {
        output: options.number("OutputType", 1),
        copies: options.number("NumberOfCopies", 1),
        is_collated: options.number("Collate", -1) != 0,
        with_hidden: options.number("PrintHiddenSlides", -1) != 0,
        slides,
    })
}

fn add_printing(library: &mut Library) {
    library.class::<PrintOptions>("PrintOptions", |class| {
        common(class);
        keep(
            class,
            &[
                ("OutputType", "PpPrintOutputType", 1),
                ("NumberOfCopies", "Long", 1),
                ("Collate", "MsoTriState", -1),
                ("PrintHiddenSlides", "MsoTriState", -1),
                ("RangeType", "PpPrintRangeType", 1),
                ("SlideShowName", "String", 0),
                ("PrintColorType", "PpPrintColorType", 1),
                ("FitToPage", "MsoTriState", 0),
                ("FrameSlides", "MsoTriState", 0),
                ("HandoutOrder", "PpPrintHandoutOrder", 1),
                ("HighQuality", "MsoTriState", 0),
                ("PrintComments", "MsoTriState", 0),
                ("PrintFontsAsGraphics", "MsoTriState", 0),
                ("PrintInBackground", "MsoTriState", -1),
                ("sectionIndex", "Long", 1),
                ("ActivePrinter", "String", 0),
            ],
        );
        class.get("Ranges As PrintRanges", |_, this| Ok(Object::new(PrintRanges(this.0.clone())).into()));
    });
    fn all(deck: &DeckPlace) -> Vec<(usize, usize)> {
        let ranges = deck.app.0.print_ranges.borrow();
        ranges.iter().filter(|range| range.0 == deck.deck.id()).map(|range| (range.1, range.2)).collect()
    }
    library.class::<PrintRanges>("PrintRanges", |class| {
        common(class);
        class
            .function("Item(Index As Long) As PrintRange", |call, this| {
                let (index, count) = (call.long(0)?, all(&this.0).len());
                let at = usize::try_from(index - 1).ok().filter(|at| *at < count);
                Ok(Object::new(PrintRange(
                    this.0.clone(),
                    at.ok_or_else(|| out_of_range("PrintRanges", index, count))?,
                ))
                .into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(all(&this.0).len())))
            .function("Add(Start As Long, End As Long) As PrintRange", |call, this| {
                let slide = |value: i32| usize::try_from(value - 1).map_err(|_| Fault::argument());
                let (first, last) = (slide(call.long(0)?)?, slide(call.long(1)?)?);
                let (first, last) = (first.min(last), first.max(last));
                this.0.app.0.print_ranges.borrow_mut().push((this.0.deck.id(), first, last));
                Ok(Object::new(PrintRange(this.0.clone(), all(&this.0).len() - 1)).into())
            })
            .method("ClearAll", |_, this| {
                let id = this.0.deck.id();
                this.0.app.0.print_ranges.borrow_mut().retain(|range| range.0 != id);
                Ok(())
            })
            .items(|_, this| {
                let all = 0..all(&this.0).len();
                Ok(listed(all.map(|at| Object::new(PrintRange(this.0.clone(), at)).into()).collect()))
            });
    });
    library.class::<PrintRange>("PrintRange", |class| {
        fn own(this: &PrintRange) -> Outcome<(usize, usize)> {
            all(&this.0)
                .get(this.1)
                .copied()
                .ok_or_else(|| failed("PrintRange (unknown member) : Object does not exist."))
        }
        common(class);
        class
            .get("Start As Long", |_, this| Ok(count(own(this)?.0 + 1)))
            .get("End As Long", |_, this| Ok(count(own(this)?.1 + 1)))
            .method("Delete", |_, this| {
                own(this)?;
                let id = this.0.deck.id();
                let mut ranges = this.0.app.0.print_ranges.borrow_mut();
                let at = ranges.iter().enumerate().filter(|(_, range)| range.0 == id).nth(this.1).map(|found| found.0);
                if let Some(at) = at {
                    ranges.remove(at);
                }
                Ok(())
            });
    });
}

/// The properties of a file: the ones of Office, or the user's own.
struct Properties {
    deck: DeckPlace,
    is_custom: bool,
}

pub(crate) fn properties(deck: &DeckPlace, is_custom: bool) -> Rc<dyn PropertyStore> {
    Rc::new(Properties { deck: deck.clone(), is_custom })
}

/// The properties that Office has for every file, in their order.
const BUILT_IN: [&str; 30] = [
    "Title",
    "Subject",
    "Author",
    "Keywords",
    "Comments",
    "Template",
    "Last Author",
    "Revision Number",
    "Application Name",
    "Last Print Date",
    "Creation Date",
    "Last Save Time",
    "Total Editing Time",
    "Number of Pages",
    "Number of Words",
    "Number of Characters",
    "Security",
    "Category",
    "Format",
    "Manager",
    "Company",
    "Number of Bytes",
    "Number of Lines",
    "Number of Paragraphs",
    "Number of Slides",
    "Number of Notes",
    "Number of Hidden Slides",
    "Number of Multimedia Clips",
    "Hyperlink Base",
    "Number of Characters (with spaces)",
];

/// The field of a built-in property, and whether it is a date.
fn field<'p>(own: &'p mut CoreProperties, name: &str) -> Option<(&'p mut Option<String>, bool)> {
    Some(match name {
        "Title" => (&mut own.title, false),
        "Subject" => (&mut own.subject, false),
        "Author" => (&mut own.creator, false),
        "Keywords" => (&mut own.keywords, false),
        "Comments" => (&mut own.description, false),
        "Last Author" => (&mut own.last_modified_by, false),
        "Revision Number" => (&mut own.revision, false),
        "Category" => (&mut own.category, false),
        "Last Print Date" => (&mut own.last_printed, true),
        "Creation Date" => (&mut own.created, true),
        "Last Save Time" => (&mut own.modified, true),
        _ => return None,
    })
}

/// The properties that only the other file with properties has.
fn extended(name: &str) -> Option<&'static str> {
    Some(match name {
        "Template" => "Template",
        "Total Editing Time" => "TotalTime",
        "Format" => "PresentationFormat",
        "Manager" => "Manager",
        "Company" => "Company",
        "Hyperlink Base" => "HyperlinkBase",
        _ => return None,
    })
}

/// What can be counted in a presentation.
fn counted(document: &Presentation, name: &str) -> Option<usize> {
    let slides = || (0..document.slide_count()).map(|at| document.slide(at));
    let texts = || {
        let mut texts: Vec<TextBody> = Vec::new();
        for slide in slides() {
            slide.shapes.iter().for_each(|shape| shape.visit(&mut |own| texts.extend(own.text.as_deref().cloned())));
        }
        texts
    };
    Some(match name {
        "Number of Slides" => document.slide_count(),
        "Number of Hidden Slides" => slides().filter(|slide| slide.is_hidden()).count(),
        "Number of Notes" => (0..document.slide_count()).filter(|at| document.notes(*at).is_some()).count(),
        "Number of Multimedia Clips" => {
            let mut count = 0;
            for slide in slides() {
                slide
                    .shapes
                    .iter()
                    .for_each(|shape| shape.visit(&mut |own| count += usize::from(own.media().is_some())));
            }
            count
        }
        "Number of Words" => texts().iter().map(|text| text.text().split_whitespace().count()).sum(),
        "Number of Paragraphs" => texts().iter().map(|text| text.paragraphs.len()).sum(),
        _ => return None,
    })
}

impl PropertyStore for Properties {
    fn names(&self) -> Vec<String> {
        if !self.is_custom {
            return BUILT_IN.iter().map(|name| (*name).to_owned()).collect();
        }
        let names = |document: &Presentation| document.custom_properties().items.into_iter().map(|own| own.0).collect();
        self.deck.read(names).unwrap_or_default()
    }

    fn get(&self, name: &str) -> Value {
        let value = self.deck.read(|document| {
            if self.is_custom {
                let own = document.custom_properties();
                return match own.get(name) {
                    Some(CustomValue::Text(text)) => Value::text(&**text),
                    Some(CustomValue::Integer(number)) => {
                        i32::try_from(*number).map_or(Value::Double(*number as f64), Value::Long)
                    }
                    Some(CustomValue::Number(number)) => Value::Double(*number),
                    Some(CustomValue::Boolean(is_on)) => Value::Boolean(*is_on),
                    Some(CustomValue::Date(text)) => date_of(text),
                    Some(CustomValue::Other(element)) => Value::text(element.text()),
                    None => Value::Empty,
                };
            }
            let mut own = CoreProperties::clone(&document.properties);
            if let Some((value, is_date)) = field(&mut own, name) {
                let value = value.take();
                return match (is_date, value) {
                    (true, value) => value.map_or(Value::Empty, |text| date_of(&text)),
                    (false, value) => Value::text(value.unwrap_or_default()),
                };
            }
            if let Some(name) = extended(name) {
                let value = document.extended_properties().get(name).unwrap_or_default();
                return match value.parse::<i32>() {
                    Ok(number) if name == "TotalTime" => Value::Long(number),
                    _ => Value::text(value),
                };
            }
            match name {
                "Application Name" => Value::text("Microsoft Office PowerPoint"),
                "Security" => Value::Long(0),
                name => counted(document, name).map_or(Value::Empty, count),
            }
        });
        value.unwrap_or(Value::Empty)
    }

    fn set(&self, name: &str, value: &Value) -> Outcome<()> {
        self.deck.change(|document| {
            if self.is_custom {
                let mut own = document.custom_properties();
                let value = match value {
                    Value::Boolean(is_on) => CustomValue::Boolean(*is_on),
                    Value::Byte(_) | Value::Integer(_) | Value::Long(_) => CustomValue::Integer(value.to_i64()?),
                    Value::Single(_) | Value::Double(_) | Value::Currency(_) => CustomValue::Number(value.to_f64()?),
                    Value::Date(_) => CustomValue::Date(time_of(value)?),
                    value => CustomValue::Text(value.to_str()?),
                };
                match own.items.iter_mut().find(|own| own.0.eq_ignore_ascii_case(name)) {
                    Some(known) => known.1 = value,
                    None => own.items.push((name.to_owned(), value)),
                }
                document.set_custom_properties(&own);
                return Ok(());
            }
            let mut own = CoreProperties::clone(&document.properties);
            if let Some((place, is_date)) = field(&mut own, name) {
                let value = if is_date { time_of(value)? } else { value.to_str()? };
                *place = (!value.is_empty()).then_some(value);
                document.set_properties(own);
                return Ok(());
            }
            let name = extended(name).ok_or_else(|| Fault::error(445))?;
            let mut own = document.extended_properties();
            own.set(name, value.to_str()?.as_str());
            document.set_extended_properties(&own);
            Ok(())
        })
    }

    fn remove(&self, name: &str) -> Outcome<()> {
        if !self.is_custom {
            return Err(Fault::error(445));
        }
        self.deck.change(|document| {
            let mut own = document.custom_properties();
            own.items.retain(|own| !own.0.eq_ignore_ascii_case(name));
            document.set_custom_properties(&own);
            Ok(())
        })
    }
}

/// A list that has nothing, as there are no such things here.
struct EmptyList(PowerPoint, &'static str);

impl HostObject for EmptyList {
    fn class(&self) -> (&'static str, &'static str) {
        (LIBRARY, self.1)
    }
}

impl Member for EmptyList {
    fn app(&self) -> &PowerPoint {
        &self.0
    }

    fn parent(&self) -> Object {
        application::object(&self.0)
    }
}

pub(crate) fn empty_list(app: &PowerPoint, name: &'static str) -> Object {
    Object::new(EmptyList(app.clone(), name))
}

pub(crate) fn add_empty_list(library: &mut Library, names: &[&'static str]) {
    for name in names {
        library.class::<EmptyList>(name, |class| {
            common(class);
            class
                .function("Item(Index) As Object", |call, this| {
                    let index = call.plain(0)?;
                    Err(match index {
                        Value::String(text) => not_found(this.1, &text.to_str()),
                        index => out_of_range(this.1, index.to_i32()?, 0),
                    })
                })
                .is_default()
                .get("Count As Long", |_, _| Ok(Value::Long(0)))
                .items(|_, _| Ok(listed(Vec::new())));
        });
    }
}

pub(crate) fn add(library: &mut Library) {
    add_tags(library);
    add_comments(library);
    add_headers(library);
    add_sections(library);
    add_guides(library);
    add_fonts(library);
    add_printing(library);
}
