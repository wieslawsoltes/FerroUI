//! `Slides`, `Slide` and `SlideRange`

use crate::host::PictureRequest;
use crate::place::{DeckPlace, SheetKey, SheetPlace};
use crate::powerpoint::{failed, only_for, out_of_range};
use crate::{
    animation, common, count, details, flag, host_object, links, listed, looks, masters, mixed, place_of_value,
    presentations, this, transition, Member, PowerPoint, MIXED,
};
use ferroui_presentation::edit::{Clip, Selection};
use ferroui_presentation::model::{Background, PasteLook, Presentation, Sheet, SheetRef};
use ferroui_visualbasic_runtime::{Call, CallKind, ClassBuilder, Fault, Library, Object, Outcome, Value};
use std::ops::Range;
use std::rc::Rc;

/// `Slides`
struct Slides(DeckPlace);
host_object!(Slides, "Slides");

impl Member for Slides {
    fn app(&self) -> &PowerPoint {
        &self.0.app
    }

    fn parent(&self) -> Object {
        presentations::object(&self.0)
    }
}

/// `Slide`
pub(crate) struct Slide(pub SheetPlace);
host_object!(Slide, "Slide", |this, other| this.0.is(&other.0));

impl Member for Slide {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        presentations::object(&self.0.deck)
    }
}

/// `SlideRange`
pub(crate) struct SlideRange {
    pub deck: DeckPlace,
    pub slides: Vec<SheetKey>,
}
host_object!(SlideRange, "SlideRange");

impl Member for SlideRange {
    fn app(&self) -> &PowerPoint {
        &self.deck.app
    }

    fn parent(&self) -> Object {
        presentations::object(&self.deck)
    }
}

/// What stands for one slide or for several.
pub(crate) trait SlideLike: Member {
    fn places(&self) -> Vec<SheetPlace>;

    fn first(&self) -> Outcome<SheetPlace> {
        self.places().into_iter().next().ok_or_else(|| out_of_range("SlideRange", 1, 0))
    }

    /// The one slide that a member is for, which fits no other number of them.
    fn single(&self) -> Outcome<SheetPlace> {
        let mut places = self.places();
        if places.len() > 1 {
            return Err(only_for("a single slide"));
        }
        places.pop().ok_or_else(|| out_of_range("SlideRange", 1, 0))
    }
}

impl SlideLike for Slide {
    fn places(&self) -> Vec<SheetPlace> {
        vec![self.0.clone()]
    }
}

impl SlideLike for SlideRange {
    fn places(&self) -> Vec<SheetPlace> {
        self.slides.iter().map(|key| self.deck.sheet(key.clone())).collect()
    }
}

pub(crate) fn all(place: &DeckPlace) -> Object {
    Object::new(Slides(place.clone()))
}

pub(crate) fn object(place: &SheetPlace) -> Object {
    Object::new(Slide(place.clone()))
}

pub(crate) fn range(deck: &DeckPlace, slides: Vec<SheetKey>) -> Object {
    Object::new(SlideRange { deck: deck.clone(), slides })
}

/// The name of a slide: its own, or one with its number.
pub(crate) fn name_of(sheet: &Sheet, id: u32) -> String {
    if sheet.name.is_empty() {
        format!("Slide{}", i64::from(id) - 255)
    } else {
        sheet.name.clone()
    }
}

/// The kinds of layouts with their numbers of `PpSlideLayout`, and what the file calls them. Kinds that
/// new presentations do not have come with one that does the same.
const LAYOUTS: [(i32, &[&str]); 34] = [
    (1, &["title"]),
    (2, &["obj", "tx"]),
    (3, &["twoObj", "twoColTx"]),
    (4, &["tbl", "obj"]),
    (5, &["txAndChart", "twoObj"]),
    (6, &["chartAndTx", "twoObj"]),
    (7, &["dgm", "obj"]),
    (8, &["chart", "obj"]),
    (9, &["txAndClipArt", "twoObj"]),
    (10, &["clipArtAndTx", "twoObj"]),
    (11, &["titleOnly"]),
    (12, &["blank"]),
    (13, &["txAndObj", "twoObj"]),
    (14, &["objAndTx", "twoObj"]),
    (15, &["objOnly", "obj"]),
    (16, &["obj"]),
    (17, &["txAndMedia", "twoObj"]),
    (18, &["mediaAndTx", "twoObj"]),
    (19, &["objOverTx", "obj"]),
    (20, &["txOverObj", "obj"]),
    (21, &["txAndTwoObj", "twoObj"]),
    (22, &["twoObjAndTx", "twoObj"]),
    (23, &["twoObjOverTx", "twoObj"]),
    (24, &["fourObj", "twoTxTwoObj"]),
    (25, &["vertTx"]),
    (26, &["clipArtAndVertTx", "vertTx"]),
    (27, &["vertTitleAndTx"]),
    (28, &["vertTitleAndTxOverChart", "vertTitleAndTx"]),
    (29, &["twoObj"]),
    (30, &["objAndTwoObj", "twoObj"]),
    (31, &["twoObjAndObj", "twoObj"]),
    (33, &["secHead"]),
    (34, &["twoTxTwoObj"]),
    (35, &["objTx"]),
];
/// A picture with its text, and a layout of the user's own.
const PICTURE_LAYOUT: (i32, &str) = (36, "picTx");
const CUSTOM_LAYOUT: i32 = 32;

/// The layout of a master for a number of `PpSlideLayout`.
fn layout_of_number(document: &Presentation, master: usize, number: i32) -> Option<usize> {
    let names = match number {
        36 => &[PICTURE_LAYOUT.1][..],
        number => LAYOUTS.iter().find(|layout| layout.0 == number)?.1,
    };
    let kind = |index: usize| document.layout(master, index)?.attribute("type").map(str::to_owned);
    names.iter().find_map(|name| (0..document.layout_count(master)).find(|index| kind(*index).as_deref() == Some(name)))
}

/// The number of `PpSlideLayout` of a layout.
fn number_of_layout(layout: &Sheet) -> i32 {
    match layout.attribute("type") {
        // A title and something below it is for text first.
        Some("obj" | "tx") => 2,
        Some("twoObj") => 29,
        Some(kind) if kind == PICTURE_LAYOUT.1 => PICTURE_LAYOUT.0,
        Some(kind) => LAYOUTS.iter().find(|layout| layout.1[0] == kind).map_or(CUSTOM_LAYOUT, |layout| layout.0),
        None => CUSTOM_LAYOUT,
    }
}

fn slide_ids(document: &Presentation) -> Vec<u32> {
    (0..document.slide_count()).filter_map(|index| document.slide_id(index)).collect()
}

fn keys_in(document: &Presentation, places: Range<usize>) -> Vec<SheetKey> {
    places.filter_map(|index| document.slide_id(index).map(SheetKey::Slide)).collect()
}

/// A place for new slides from 1 on, which can be the one behind the last.
fn place_for_new(call: &mut Call<'_>, at: usize, count: usize) -> Outcome<usize> {
    let index = call.long(at)?;
    let place = usize::try_from(index - 1).ok().filter(|place| *place <= count);
    place.ok_or_else(|| out_of_range("Slides", index, count + 1))
}

/// Raises the event for a new slide, and gives its object.
fn told(call: &mut Call<'_>, deck: &DeckPlace, key: SheetKey) -> Outcome {
    let slide: Value = object(&deck.sheet(key)).into();
    deck.app.raise(call.machine, "PresentationNewSlide", std::slice::from_ref(&slide));
    Ok(slide)
}

impl Slides {
    fn names(&self) -> Outcome<Vec<String>> {
        self.0.read(|document| {
            let name = |index: usize| Some(name_of(&document.slide(index), document.slide_id(index)?));
            (0..document.slide_count()).filter_map(name).collect()
        })
    }

    fn key(&self, value: &Value) -> Outcome<SheetKey> {
        let names = if matches!(value, Value::String(_)) { self.names()? } else { Vec::new() };
        let count = self.0.slide_count()?;
        self.0.slide_key(place_of_value(value, "Slides", count, |at| names[at].clone())?)
    }

    fn insert(
        &self,
        call: &mut Call<'_>,
        layout: impl FnOnce(&Presentation, usize) -> Outcome<(usize, usize)>,
    ) -> Outcome {
        let at = place_for_new(call, 0, self.0.slide_count()?)?;
        let key = self.0.change(|document| {
            let (master, layout) = layout(document, at)?;
            if !document.add_slide(at, master, layout) {
                return Err(failed("Slides (unknown member) : The layout does not exist."));
            }
            document.slide_id(at).map(SheetKey::Slide).ok_or_else(|| Fault::error(5))
        })?;
        told(call, &self.0, key)
    }

    /// `InsertFromFile(FileName, Index, [SlideStart], [SlideEnd])`
    fn insert_file(&self, call: &mut Call<'_>) -> Outcome {
        let (path, count) = (call.string(0)?, self.0.slide_count()?);
        let after = usize::try_from(call.long(1)?).ok().filter(|after| *after <= count);
        let after = after.ok_or_else(Fault::argument)?;
        let source = presentations::read_presentation(call.machine, &path)?;
        let all = source.slide_count();
        let first = usize::try_from(call.long_or(2, 1)? - 1).unwrap_or(0);
        let last = usize::try_from(call.long_or(3, -1)?).unwrap_or(all).min(all);
        let chosen: Vec<usize> = (first..last.max(first)).collect();
        let inserted = self
            .0
            .change(|document| Ok(document.import_slides(&source, &chosen, after, presentations::INSERTED).len()))?;
        Ok(super::count(inserted))
    }

    /// Pastes the slides that were copied.
    fn paste(&self, call: &mut Call<'_>) -> Outcome {
        let at = if call.has(0) { place_for_new(call, 0, self.0.slide_count()?)? } else { self.0.slide_count()? };
        let clip = self.0.app.0.clip.borrow().clone();
        let source = clip.as_ref().and_then(|clip| clip.slides());
        let (source, slides) = source.ok_or_else(|| {
            failed("Slides (unknown member) : Invalid request.  Clipboard is empty or contains data which may not be pasted here.")
        })?;
        let keys = self.0.change(|document| {
            let places = document.import_slides(source, slides, at, PasteLook::Destination);
            Ok(keys_in(document, places))
        })?;
        Ok(range(&self.0, keys).into())
    }
}

/// Writes every slide of a presentation as a picture into a folder.
pub(crate) fn export_all(call: &mut Call<'_>, place: &DeckPlace) -> Outcome<()> {
    let (folder, filter, size) = (call.string(0)?, call.string(1)?, size_of(call, 2)?);
    let separator = if folder.contains('/') { '/' } else { '\\' };
    if let Some(files) = call.machine.environment().files() {
        if files.info(&folder).is_err() {
            files.create_folder(&folder)?;
        }
    }
    for slide in 0..place.slide_count()? {
        let path =
            format!("{}{separator}Slide{}.{}", folder.trim_end_matches(['/', '\\']), slide + 1, filter.to_uppercase());
        let request = PictureRequest { path, filter: filter.to_uppercase(), slide, size };
        place.deck.export_picture(&request).map_err(failed)?;
    }
    Ok(())
}

/// The size of a picture in two arguments, where there is one.
fn size_of(call: &mut Call<'_>, at: usize) -> Outcome<Option<(u32, u32)>> {
    let (width, height) = (call.long_or(at, 0)?, call.long_or(at + 1, 0)?);
    Ok(match (u32::try_from(width), u32::try_from(height)) {
        (Ok(width), Ok(height)) if width > 0 && height > 0 => Some((width, height)),
        _ => None,
    })
}

/// What all slides say of something; `None` where they differ.
fn common_of<T: PartialEq>(this: &dyn SlideLike, read: impl Fn(&SheetPlace) -> Outcome<T>) -> Outcome<Option<T>> {
    let mut values = this.places().into_iter().map(|place| read(&place)).collect::<Outcome<Vec<_>>>()?.into_iter();
    let first = values.next();
    Ok(first.filter(|first| values.all(|value| value == *first)))
}

/// The places of slides, in their order.
fn indexes(this: &dyn SlideLike) -> Outcome<Vec<usize>> {
    let mut places = this.places().iter().map(SheetPlace::slide).collect::<Outcome<Vec<_>>>()?;
    places.sort_unstable();
    Ok(places)
}

/// Copies slides for `Paste`.
fn copy(this: &dyn SlideLike) -> Outcome<()> {
    let (place, slides) = (this.first()?, indexes(this)?);
    let clip = place.deck.read(|document| Clip::of_slides(document, &slides))?;
    *this.app().0.clip.borrow_mut() = Some(Rc::new(clip));
    Ok(())
}

fn delete(this: &dyn SlideLike) -> Outcome<()> {
    let slides = indexes(this)?;
    this.first()?.deck.edit(|editor| editor.on_slides(&slides, |editor| editor.delete_slides())).map(drop)
}

/// The places of a sheet that is no slide: of these the objects are others.
fn owner(place: &SheetPlace) -> Object {
    match place.key {
        SheetKey::Slide(_) => object(place),
        SheetKey::Notes(_) => range(&place.deck, vec![place.key.clone()]),
        SheetKey::Layout(_) => masters::layout(place),
        _ => masters::of_key(place),
    }
}

/// The object of any sheet.
pub(crate) fn sheet_object(place: &SheetPlace) -> Object {
    owner(place)
}

/// What a layout or a master has as well: its shapes, its background and what belongs to them.
pub(crate) fn add_sheet_members<T: Member>(class: &mut ClassBuilder<'_, T>, place: fn(&T) -> Outcome<SheetPlace>) {
    let get = |class: &mut ClassBuilder<'_, T>, signature: &'static str, read: fn(&SheetPlace) -> Outcome| {
        class.member(CallKind::Get, signature, move |call| read(&place(this::<T>(call)?)?));
    };
    get(class, "Shapes As Shapes", |place| Ok(crate::range::all(place).into()));
    get(class, "Background As ShapeRange", |place| Ok(looks::background(place).into()));
    get(class, "HeadersFooters As HeadersFooters", |place| Ok(details::headers(place).into()));
    get(class, "Hyperlinks As Hyperlinks", |place| Ok(links::all(place).into()));
    get(class, "TimeLine As TimeLine", |place| Ok(animation::time_line(place).into()));
    get(
        class,
        "SlideShowTransition As SlideShowTransition",
        |place| Ok(transition::object(vec![place.clone()]).into()),
    );
    get(class, "ThemeColorScheme As ThemeColorScheme", |place| Ok(masters::colors(place).into()));
    get(class, "ColorScheme As ColorScheme", |place| Ok(masters::old_colors(place).into()));
    get(class, "CustomerData As Object", |_| Err(Fault::error(445)));
}

/// What a slide and several slides have.
fn add_members<T: SlideLike>(class: &mut ClassBuilder<'_, T>) {
    common(class);
    class.get("SlideShowTransition As SlideShowTransition", |_, this| {
        this.first()?;
        Ok(transition::object(this.places()).into())
    });
    add_sheet_members(class, |this: &T| this.single());
    class
        .get("Name As String", |_, this| {
            let place = this.single()?;
            let SheetKey::Slide(id) = place.key else { return Ok(Value::text("Notes Page")) };
            Ok(Value::text(name_of(&*place.get()?, id)))
        })
        .set("Name(Value As String)", |call, this| {
            let (name, place) = (call.string(0)?, this.single()?);
            let own = place.slide().ok();
            let is_known = place.deck.read(|document| {
                let named = |index: usize| Some(name_of(&document.slide(index), document.slide_id(index)?));
                (0..document.slide_count()).any(|index| Some(index) != own && named(index).as_deref() == Some(&*name))
            });
            if is_known? {
                return Err(failed(format_args!("Slide.Name : Error (unknown member): Duplicate name: {name}")));
            }
            place.change(|sheet| sheet.name = name)
        })
        .get("SlideID As Long", |_, this| match this.single()?.key {
            SheetKey::Slide(id) | SheetKey::Notes(id) => Ok(Value::Long(id as i32)),
            _ => Err(only_for("a slide")),
        })
        .get("SlideIndex As Long", |_, this| Ok(count(this.single()?.slide()? + 1)))
        .get("SlideNumber As Long", |_, this| {
            let place = this.single()?;
            let first = place.deck.read(Presentation::first_number)?;
            Ok(Value::Long(first + place.slide()? as i32))
        })
        .get("SectionIndex As Long", |_, this| section_index(&this.single()?))
        .get("sectionIndex As Long", |_, this| section_index(&this.single()?))
        .get("Tags As Tags", |_, this| {
            let place = this.single()?;
            Ok(details::tags(&place.deck, details::TagsOf::Sheet(place.key.clone())).into())
        })
        .get("Comments As Comments", |_, this| Ok(details::comments(&this.single()?).into()))
        .get("Design As Design", |_, this| {
            let place = this.first()?;
            let master = master_of(&place)?;
            Ok(masters::design(&place.deck, master)?.into())
        })
        .set_either(["Design(Value As Design)", "Design(Value As Any)"], |call, this| {
            let object = call.object(0)?;
            let design = object.downcast::<masters::Design>().ok_or_else(Fault::mismatch)?;
            let slides = indexes(this)?;
            design.apply(&this.first()?.deck, &slides)
        })
        .get("Master As Master", |_, this| {
            let place = this.first()?;
            match place.key {
                SheetKey::Notes(_) => Ok(masters::of_key(&place.deck.sheet(SheetKey::NotesMaster)).into()),
                _ => Ok(masters::master(&place.deck, master_of(&place)?)?.into()),
            }
        })
        .get("CustomLayout As CustomLayout", |_, this| {
            let place = this.single()?;
            let slide = place.slide()?;
            let key = place.deck.read(|document| {
                let (master, layout) = document.layout_of(&document.slide(slide))?;
                SheetKey::of(document, SheetRef::Layout(master, layout))
            })?;
            Ok(masters::layout(&place.deck.sheet(key.ok_or_else(|| Fault::error(5))?)).into())
        })
        .set_either(["CustomLayout(Value As CustomLayout)", "CustomLayout(Value As Any)"], |call, this| {
            let object = call.object(0)?;
            let layout = object.downcast::<masters::CustomLayout>().ok_or_else(Fault::mismatch)?;
            let (slides, place) = (indexes(this)?, this.first()?);
            if !layout.0.deck.is(&place.deck) {
                return Err(failed(
                    "Slide.CustomLayout : Invalid request.  The layout belongs to another presentation.",
                ));
            }
            let SheetRef::Layout(master, layout) = layout.0.view()? else { return Err(Fault::mismatch()) };
            set_layout(&place.deck, &slides, master, layout)
        })
        .get("Layout As PpSlideLayout", |_, this| {
            let number = common_of(this, |place| {
                let slide = place.slide()?;
                place.deck.read(|document| {
                    let (master, layout) = document.layout_of(&document.slide(slide)).unwrap_or((0, 0));
                    document.layout(master, layout).map_or(CUSTOM_LAYOUT, |layout| number_of_layout(&layout))
                })
            })?;
            Ok(Value::Long(number.unwrap_or(MIXED)))
        })
        .set("Layout(Value As PpSlideLayout)", |call, this| {
            let (number, slides, place) = (call.long(0)?, indexes(this)?, this.first()?);
            let master = master_of(&place)?;
            let layout = place.deck.read(|document| layout_of_number(document, master, number))?;
            set_layout(&place.deck, &slides, master, layout.ok_or_else(Fault::argument)?)
        })
        .get("FollowMasterBackground As MsoTriState", |_, this| {
            Ok(mixed(common_of(this, |place| Ok(place.get()?.background.is_none()))?))
        })
        .set("FollowMasterBackground(Value As MsoTriState)", |call, this| {
            for place in this.places() {
                let follows = flag(call, 0, || Ok(place.get()?.background.is_none()))?;
                follow_background(&place, follows)?;
            }
            Ok(())
        })
        .get("DisplayMasterShapes As MsoTriState", |_, this| {
            Ok(mixed(common_of(this, |place| Ok(place.get()?.shows_master_shapes()))?))
        })
        .set("DisplayMasterShapes(Value As MsoTriState)", |call, this| {
            for place in this.places() {
                let shows = flag(call, 0, || Ok(place.get()?.shows_master_shapes()))?;
                place.change(|sheet| sheet.set_shows_master_shapes(shows))?;
            }
            Ok(())
        })
        .get("BackgroundStyle As MsoBackgroundStyleIndex", |_, this| Ok(Value::Long(background_style(&this.first()?)?)))
        .set("BackgroundStyle(Value As MsoBackgroundStyleIndex)", |call, this| {
            let (number, slides, place) = (call.long(0)?, indexes(this)?, this.first()?);
            set_background_style(&place, &slides, number)
        })
        .get("HasNotesPage As MsoTriState", |_, this| {
            let place = this.single()?;
            let slide = place.slide()?;
            Ok(crate::state(place.deck.read(|document| document.notes_sheet(slide).is_some())?))
        })
        .get("NotesPage As SlideRange", |_, this| {
            let places = this.places();
            let keys = places.iter().map(notes_of).collect::<Outcome<Vec<_>>>()?;
            Ok(range(&this.first()?.deck, keys).into())
        })
        .get("PrintSteps As Long", |_, this| {
            let steps = |place| animation::clicks(place).map(|clicks| clicks + 1);
            Ok(count(this.places().iter().map(steps).sum::<Outcome<usize>>()?))
        })
        .method("Delete", |_, this| delete(this))
        .method("Copy", |_, this| copy(this))
        .method("Cut", |_, this| {
            copy(this)?;
            delete(this)
        })
        .function("Duplicate As SlideRange", |call, this| {
            let (slides, place) = (indexes(this)?, this.first()?);
            let at = slides.last().map_or(0, |last| last + 1);
            let keys = place.deck.change(|document| {
                let source = document.clone();
                let places = document.import_slides(&source, &slides, at, PasteLook::Destination);
                Ok(keys_in(document, places))
            })?;
            for key in &keys {
                told(call, &place.deck, key.clone())?;
            }
            Ok(range(&place.deck, keys).into())
        })
        .method("MoveTo(toPos As Long)", |call, this| {
            let (slides, place) = (indexes(this)?, this.first()?);
            let all = place.deck.slide_count()?;
            let index = call.long(0)?;
            let to = usize::try_from(index - 1).ok().filter(|to| *to < all);
            let to = to.ok_or_else(|| out_of_range("Slide", index, all))?;
            // The slides that move are not counted at their new place.
            let before = slides.iter().filter(|slide| **slide <= to).count();
            let target = if before > 0 { (to + 1).max(slides[before - 1] + 1) } else { to };
            place.deck.edit(|editor| editor.on_slides(&slides, |editor| editor.move_slides(target))).map(drop)
        })
        .method("MoveToSectionStart(toSection As Long)", |call, this| {
            let (slides, place) = (indexes(this)?, this.first()?);
            let section = usize::try_from(call.long(0)? - 1).map_err(|_| Fault::argument())?;
            let to = place.deck.read(|document| {
                let sections = document.sections();
                let before: usize = sections.iter().take(section).map(|section| section.slides.len()).sum();
                (section < sections.len()).then_some(before)
            })?;
            let to = to.ok_or_else(Fault::argument)?;
            place.deck.edit(|editor| {
                editor.on_slides(&slides, |editor| editor.move_slides(to));
                editor.change_document("Macro", |document| {
                    let ids: Vec<u32> = (to..to + slides.len()).filter_map(|index| document.slide_id(index)).collect();
                    document.move_to_section(&ids, section);
                    true
                });
            })
        })
        .method("Select", |_, this| {
            let (slides, place) = (indexes(this)?, this.first()?);
            let Some(first) = slides.first().copied() else { return Ok(()) };
            place.deck.app.host().activate(&*place.deck.deck);
            place.deck.editor(|editor| {
                editor.select_slides(&slides, first);
                editor.select(Selection::default());
            })
        })
        .method(
            "Export(FileName As String, FilterName As String, [ScaleWidth As Long], [ScaleHeight As Long])",
            |call, this| {
                let place = this.single()?;
                let (path, filter, size) = (call.string(0)?, call.string(1)?.to_uppercase(), size_of(call, 2)?);
                let request = PictureRequest { path, filter, slide: place.slide()?, size };
                place.deck.deck.export_picture(&request).map_err(failed)
            },
        )
        .method("ApplyTemplate(FileName As String)", |call, this| {
            let (path, slides) = (call.string(0)?, indexes(this)?);
            presentations::apply_look(&this.first()?.deck, call.machine, &path, Some(&slides))
        })
        .method("ApplyTheme(themeName As String)", |call, this| {
            let (path, slides) = (call.string(0)?, indexes(this)?);
            presentations::apply_look(&this.first()?.deck, call.machine, &path, Some(&slides))
        });
}

fn section_index(place: &SheetPlace) -> Outcome {
    let slide = place.slide()?;
    Ok(count(place.deck.read(|document| document.section_of(slide).map_or(0, |section| section + 1))?))
}

/// The master of a slide.
pub(crate) fn master_of(place: &SheetPlace) -> Outcome<usize> {
    let slide = place.slide()?;
    Ok(place.deck.read(|document| document.layout_of(&document.slide(slide)))?.map_or(0, |(master, _)| master))
}

fn set_layout(deck: &DeckPlace, slides: &[usize], master: usize, layout: usize) -> Outcome<()> {
    deck.change(|document| {
        slides.iter().for_each(|slide| document.set_layout(*slide, master, layout));
        Ok(())
    })
}

/// The page of notes of a slide, which is made when there is none yet.
fn notes_of(place: &SheetPlace) -> Outcome<SheetKey> {
    let SheetKey::Slide(id) = place.key else { return Err(only_for("a slide")) };
    let slide = place.slide()?;
    if place.deck.read(|document| document.notes_sheet(slide).is_none())? {
        place.deck.change(|document| {
            document.ensure_notes(slide);
            Ok(())
        })?;
    }
    Ok(SheetKey::Notes(id))
}

/// Lets a sheet have the background of the one behind it, or its own, which looks the same at first.
pub(crate) fn follow_background(place: &SheetPlace, follows: bool) -> Outcome<()> {
    let own = match follows {
        true => None,
        false => {
            let context = place.context()?;
            let sheets = [Some(&context.sheet), context.layout.as_ref(), context.master.as_ref()];
            let known = sheets.into_iter().flatten().find_map(|sheet| sheet.background.clone());
            Some(known.unwrap_or_else(|| Background::solid(ferroui_drawingml::color::DrawingColor::rgb(0xFF_FFFF))))
        }
    };
    place.change(|sheet| sheet.background = own)
}

/// The number of the background of a theme: four colors, each with three fills.
pub(crate) fn background_style(place: &SheetPlace) -> Outcome<i32> {
    use ferroui_presentation::edit::BackgroundTone;
    let context = place.context()?;
    let sheets = [Some(&context.sheet), context.layout.as_ref(), context.master.as_ref()];
    let known = sheets.into_iter().flatten().find_map(|sheet| sheet.background.as_ref());
    let Some(known) = known else { return Ok(0) };
    for (tone, number) in BackgroundTone::ALL.into_iter().zip(1..) {
        for style in 0..3 {
            if tone.background(style as u32) == *known && tone.colors() == context.colors {
                return Ok(style * 4 + number);
            }
        }
    }
    Ok(0)
}

fn set_background_style(place: &SheetPlace, slides: &[usize], number: i32) -> Outcome<()> {
    use ferroui_presentation::edit::BackgroundTone;
    let index = usize::try_from(number - 1).ok().filter(|index| *index < 12).ok_or_else(Fault::argument)?;
    let (tone, style) = (BackgroundTone::ALL[index % 4], (index / 4) as u32);
    place.deck.edit(|editor| {
        let (chosen, slide) = (editor.selected_slides().to_vec(), editor.slide());
        if let Some(first) = slides.first() {
            editor.select_slides(slides, *first);
        }
        editor.set_background_style(tone, style, false);
        if let Some(slide) = slide {
            editor.select_slides(&chosen, slide);
        }
    })
}

pub(crate) fn add(library: &mut Library) {
    library.class::<Slides>("Slides", |class| {
        common(class);
        class
            .function("Item(Index) As Slide", |call, this| {
                let index = call.plain(0)?;
                Ok(object(&this.0.sheet(this.key(&index)?)).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(this.0.slide_count()?)))
            .function("Add(Index As Long, Layout As PpSlideLayout) As Slide", |call, this| {
                let number = call.long(1)?;
                this.insert(call, |document, at| {
                    let near = at.checked_sub(1).or(Some(0)).filter(|_| document.slide_count() > 0);
                    let master = near.and_then(|near| document.layout_of(&document.slide(near)));
                    let master = master.map_or(0, |(master, _)| master);
                    Ok((master, layout_of_number(document, master, number).ok_or_else(Fault::argument)?))
                })
            })
            .function("AddSlide(Index As Long, pCustomLayout As CustomLayout) As Slide", |call, this| {
                let object = call.object(1)?;
                let layout = object.downcast::<masters::CustomLayout>().ok_or_else(Fault::mismatch)?;
                if !layout.0.deck.is(&this.0) {
                    return Err(failed(
                        "Slides.AddSlide : Invalid request.  The layout belongs to another presentation.",
                    ));
                }
                let SheetRef::Layout(master, layout) = layout.0.view()? else { return Err(Fault::mismatch()) };
                this.insert(call, |_, _| Ok((master, layout)))
            })
            .function("FindBySlideID(SlideID As Long) As Slide", |call, this| {
                let id = call.long(0)?;
                let known = this.0.read(slide_ids)?.into_iter().find(|known| *known as i32 == id);
                let known = known
                    .ok_or_else(|| failed("Slides.FindBySlideID : Invalid request.  The slide does not exist."))?;
                Ok(object(&this.0.sheet(SheetKey::Slide(known))).into())
            })
            .function(
                "InsertFromFile(FileName As String, Index As Long, [SlideStart As Long], [SlideEnd As Long]) As Long",
                |call, this| this.insert_file(call),
            )
            .function("Paste([Index As Long]) As SlideRange", |call, this| this.paste(call))
            .function("Range([Index]) As SlideRange", |call, this| {
                let keys = if call.has(0) {
                    let values = crate::values_of(call, 0)?;
                    values.iter().map(|value| this.key(value)).collect::<Outcome<Vec<_>>>()?
                } else {
                    this.0.read(slide_ids)?.into_iter().map(SheetKey::Slide).collect()
                };
                Ok(range(&this.0, keys).into())
            })
            .items(|_, this| {
                let ids = this.0.read(slide_ids)?;
                Ok(listed(ids.into_iter().map(|id| object(&this.0.sheet(SheetKey::Slide(id))).into()).collect()))
            });
    });
    library.class::<Slide>("Slide", add_members);
    library.class::<SlideRange>("SlideRange", |class| {
        class
            .function("Item(Index) As Slide", |call, this| {
                let value = call.plain(0)?;
                let places = this.places();
                let names = places.iter().map(|place| match place.key {
                    SheetKey::Slide(id) => Ok(name_of(&*place.get()?, id)),
                    _ => Ok(String::new()),
                });
                let names = names.collect::<Outcome<Vec<_>>>()?;
                let at = place_of_value(&value, "SlideRange", names.len(), |at| names[at].clone())?;
                Ok(object(&this.deck.sheet(this.slides[at].clone())).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(this.slides.len())))
            .items(|_, this| Ok(listed(this.places().iter().map(|place| object(place).into()).collect())));
        add_members(class);
    });
}
