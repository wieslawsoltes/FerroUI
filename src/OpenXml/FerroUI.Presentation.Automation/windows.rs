//! The windows of presentations, and what is selected in them.

use crate::place::{DeckPlace, SheetKey, SheetPlace};
use crate::powerpoint::{failed, only_for, out_of_range};
use crate::shapes::{Shape, ShapeOf};
use crate::text::TextRange;
use crate::{
    application, common, count, host_object, keep, listed, presentations, range, slides, state, Member, PowerPoint,
};
use ferroui_presentation::edit::Selection as Chosen;
use ferroui_presentation::model::{PasteLook, SheetRef};
use ferroui_visualbasic_host::drawing::{DrawnObject, TextRange2};
use ferroui_visualbasic_runtime::{Fault, Library, Object, Outcome, Value};
use std::rc::Rc;

/// `DocumentWindows`: all, or those of one presentation.
struct Windows(PowerPoint, Option<DeckPlace>);
host_object!(Windows, "DocumentWindows");

impl Member for Windows {
    fn app(&self) -> &PowerPoint {
        &self.0
    }

    fn parent(&self) -> Object {
        self.1.as_ref().map_or_else(|| application::object(&self.0), presentations::object)
    }
}

/// An object that belongs to the window of a presentation.
macro_rules! of_deck {
    ($($type:ident $name:literal, $parent:expr;)*) => {
        $(
            #[derive(Clone)]
            struct $type(DeckPlace);
            host_object!($type, $name, |this, other| this.0.is(&other.0));

            impl Member for $type {
                fn app(&self) -> &PowerPoint {
                    &self.0.app
                }

                fn parent(&self) -> Object {
                    let parent: fn(&DeckPlace) -> Object = $parent;
                    parent(&self.0)
                }
            }
        )*
    };
}
of_deck! {
    Window "DocumentWindow", presentations::object;
    View "View", window;
    Selection "Selection", window;
    Panes "Panes", window;
}

/// `Pane`, with its number from 1: the outline, the slide and the notes.
struct Pane(DeckPlace, i32);
host_object!(Pane, "Pane", |this, other| this.1 == other.1 && this.0.is(&other.0));

impl Member for Pane {
    fn app(&self) -> &PowerPoint {
        &self.0.app
    }

    fn parent(&self) -> Object {
        window(&self.0)
    }
}

pub(crate) fn window(deck: &DeckPlace) -> Object {
    Object::new(Window(deck.clone()))
}

pub(crate) fn all(app: &PowerPoint, deck: Option<&DeckPlace>) -> Object {
    Object::new(Windows(app.clone(), deck.cloned()))
}

pub(crate) fn selection(deck: &DeckPlace) -> Object {
    Object::new(Selection(deck.clone()))
}

impl Windows {
    fn all(&self) -> Vec<DeckPlace> {
        if let Some(deck) = &self.1 {
            return if deck.deck.has_window() { vec![deck.clone()] } else { Vec::new() };
        }
        let decks = self.0.host().decks().into_iter().filter(|deck| deck.has_window());
        let mut all: Vec<DeckPlace> = decks.map(|deck| DeckPlace { app: self.0.clone(), deck }).collect();
        // The active window is the first one.
        if let Some(active) = self.0.host().active_deck() {
            all.sort_by_key(|own| own.deck.id() != active.id());
        }
        all
    }
}

fn is_active(deck: &DeckPlace) -> bool {
    deck.app.host().active_deck().is_some_and(|active| active.id() == deck.deck.id())
}

fn add_windows(library: &mut Library) {
    library.class::<Windows>("DocumentWindows", |class| {
        common(class);
        class
            .function("Item(Index As Long) As DocumentWindow", |call, this| {
                let (index, all) = (call.long(0)?, this.all());
                let own = usize::try_from(index - 1).ok().and_then(|at| all.get(at));
                Ok(window(own.ok_or_else(|| out_of_range("DocumentWindows", index, all.len()))?).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(this.all().len())))
            .method("Arrange([arrangeStyle As PpArrangeStyle])", |_, _| Ok(()))
            .items(|_, this| Ok(listed(this.all().iter().map(|own| window(own).into()).collect())));
    });
    library.class::<Window>("DocumentWindow", |class| {
        common(class);
        class
            .get("Presentation As Presentation", |_, this| Ok(presentations::object(&this.0).into()))
            .get("View As View", |_, this| Ok(Object::new(View(this.0.clone())).into()))
            .get("Selection As Selection", |_, this| Ok(selection(&this.0).into()))
            .get("Caption As String", |_, this| Ok(Value::text(this.0.deck.name())))
            .get("Active As MsoTriState", |_, this| Ok(state(is_active(&this.0))))
            .method("Activate", |_, this| {
                this.0.app.host().activate(&*this.0.deck);
                Ok(())
            })
            .method("Close", |_, this| {
                this.0.app.end_steps();
                this.0.deck.close().map_err(failed)?;
                this.0.app.forget(this.0.deck.id());
                Ok(())
            })
            .get("ViewType As PpViewType", |_, this| Ok(Value::Long(this.0.deck.view_type())))
            .set("ViewType(Value As PpViewType)", |call, this| {
                let view = call.long(0)?;
                this.0.deck.set_view_type(view).map_err(failed)
            })
            .get("Panes As Panes", |_, this| Ok(Object::new(Panes(this.0.clone())).into()))
            .get("ActivePane As Pane", |_, this| Ok(Object::new(Pane(this.0.clone(), 2)).into()))
            .method("FitToPage", |_, this| {
                this.0.deck.set_zoom(None);
                Ok(())
            })
            .function("NewWindow As DocumentWindow", |_, _| {
                Err(failed("DocumentWindow.NewWindow : A second window of a presentation is not possible here."))
            })
            .method("LargeScroll([Down As Long], [Up As Long], [ToRight As Long], [ToLeft As Long])", |_, _| Ok(()))
            .method("SmallScroll([Down As Long], [Up As Long], [ToRight As Long], [ToLeft As Long])", |_, _| Ok(()))
            .method(
                "ScrollIntoView(Left As Single, Top As Single, Width As Single, Height As Single, [Start As MsoTriState])",
                |_, _| Ok(()),
            )
            .function("PointsToScreenPixelsX(Points As Single) As Long", |call, this| {
                let points = call.number(0)?;
                Ok(Value::Long((points / 0.75 * this.0.deck.zoom() / 100.0).round() as i32))
            })
            .function("PointsToScreenPixelsY(Points As Single) As Long", |call, this| {
                let points = call.number(0)?;
                Ok(Value::Long((points / 0.75 * this.0.deck.zoom() / 100.0).round() as i32))
            })
            .function("IsSectionExpanded(sectionIndex As Long) As Boolean", |_, _| Ok(Value::TRUE))
            .method("ExpandSection(sectionIndex As Long, Expand As Boolean)", |_, _| Ok(()));
        keep(
            class,
            &[
                ("Left", "Single", 0),
                ("Top", "Single", 0),
                ("Width", "Single", 960),
                ("Height", "Single", 540),
                ("WindowState", "PpWindowState", 3),
                ("BlackAndWhite", "MsoTriState", 0),
                ("SplitHorizontal", "Long", 20),
                ("SplitVertical", "Long", 80),
            ],
        );
    });
    library.class::<Panes>("Panes", |class| {
        fn pane(this: &Panes, at: i32) -> Value {
            Object::new(Pane(this.0.clone(), at)).into()
        }
        common(class);
        class
            .function("Item(Index As Long) As Pane", |call, this| match call.long(0)? {
                index @ 1..=3 => Ok(pane(this, index)),
                index => Err(out_of_range("Panes", index, 3)),
            })
            .is_default()
            .get("Count As Long", |_, _| Ok(Value::Long(3)))
            .items(|_, this| Ok(listed((1..=3).map(|at| pane(this, at)).collect())));
    });
    library.class::<Pane>("Pane", |class| {
        common(class);
        class
            .get("Active As MsoTriState", |_, this| Ok(state(this.1 == 2)))
            .get("ViewType As PpViewType", |_, this| {
                Ok(Value::Long(match this.1 {
                    1 => 11,
                    2 => 1,
                    _ => 3,
                }))
            })
            .method("Activate", |_, _| Ok(()));
    });
}

impl View {
    fn go_to(&self, slide: usize) -> Outcome<()> {
        self.0.editor(|editor| editor.select_slides(&[slide], slide)).map(drop)
    }
}

fn add_view(library: &mut Library) {
    library.class::<View>("View", |class| {
        common(class);
        class
            .get("Slide As Object", |_, this| {
                // In the views of masters it is the master or the layout.
                let key = this.0.editor(|editor| SheetKey::of(editor.document(), editor.view()))?;
                let key = key.ok_or_else(|| failed("View.Slide : Invalid request.  No slide is currently in view."))?;
                Ok(slides::sheet_object(&this.0.sheet(key)).into())
            })
            .set_either(["Slide(Value As Object)", "Slide(Value As Any)"], |call, this| {
                let object = call.object(0)?;
                let slide = object.downcast::<slides::Slide>().ok_or_else(Fault::mismatch)?;
                this.go_to(slide.0.slide()?)
            })
            .method("GotoSlide(Index As Long)", |call, this| {
                let (index, count) = (call.long(0)?, this.0.slide_count()?);
                let slide = usize::try_from(index - 1).ok().filter(|slide| *slide < count);
                this.go_to(slide.ok_or_else(|| out_of_range("View", index, count))?)
            })
            .get("Type As PpViewType", |_, this| Ok(Value::Long(this.0.deck.view_type())))
            .get("Zoom As Long", |_, this| Ok(Value::Long(this.0.deck.zoom().round() as i32)))
            .set("Zoom(Value As Long)", |call, this| {
                let zoom = call.long(0)?;
                if !(10..=400).contains(&zoom) {
                    return Err(failed("View.Zoom : Integer out of range.  The zoom is between 10 and 400."));
                }
                this.0.deck.set_zoom(Some(f64::from(zoom)));
                Ok(())
            })
            .get("ZoomToFit As MsoTriState", |_, _| Ok(state(false)))
            .set("ZoomToFit(Value As MsoTriState)", |call, this| {
                if call.flag(0)? {
                    this.0.deck.set_zoom(None);
                }
                Ok(())
            })
            .method("Paste", |_, this| {
                let clip = this.0.app.0.clip.borrow().clone();
                let clip = clip.ok_or_else(|| failed("View.Paste : Invalid request.  The clipboard is empty."))?;
                this.0.edit(|editor| editor.paste(&clip, PasteLook::Destination)).map(drop)
            })
            .method(
                "PasteSpecial([DataType As PpPasteDataType], [DisplayAsIcon As MsoTriState], [IconFileName As String], \
                 [IconIndex As Long], [IconLabel As String], [Link As MsoTriState])",
                |call, this| {
                    let place = Selection(this.0.clone()).chosen()?.0.ok_or_else(|| only_for("a slide"))?;
                    let shapes = crate::range::paste(&place, call.long_or(0, 0)?)?;
                    this.0.editor(|editor| editor.select(Chosen::shapes(shapes)))
                },
            );
        keep(class, &[("DisplaySlideMiniature", "MsoTriState", 0), ("MediaControlsVisible", "MsoTriState", 0)]);
    });
}

/// The numbers of `PpSelectionType`.
const NONE: i32 = 0;
const SLIDES: i32 = 1;
const SHAPES: i32 = 2;
const TEXT: i32 = 3;

impl Selection {
    fn chosen(&self) -> Outcome<(Option<SheetPlace>, Chosen)> {
        let (key, chosen) =
            self.0.editor(|editor| (SheetKey::of(editor.document(), editor.view()), editor.selection().clone()))?;
        Ok((key.map(|key| self.0.sheet(key)), chosen))
    }

    fn kind(&self) -> Outcome<i32> {
        let (place, chosen) = self.chosen()?;
        Ok(match chosen {
            Chosen { text: Some(_), .. } => TEXT,
            Chosen { shapes, .. } if !shapes.is_empty() => SHAPES,
            _ if place.is_some_and(|place| matches!(place.view(), Ok(SheetRef::Slide(_)))) => SLIDES,
            _ => NONE,
        })
    }

    fn shapes(&self) -> Outcome<(SheetPlace, Vec<u32>)> {
        let (place, chosen) = self.chosen()?;
        let place = place.filter(|_| !chosen.shapes.is_empty());
        let place = place.ok_or_else(|| {
            failed("Selection (unknown member) : Invalid request.  Nothing appropriate is currently selected.")
        })?;
        Ok((place, chosen.shapes))
    }

    fn text(&self) -> Outcome<TextRange> {
        let (place, ids) = self.shapes()?;
        let chosen = self.chosen()?.1;
        let [id] = ids[..] else { return Err(only_for("one shape")) };
        let shape = match chosen.cells {
            Some(cells) => Shape { place, of: ShapeOf::Cell(id, cells.row, cells.column) },
            None => Shape::new(&place, id),
        };
        match chosen.text {
            Some(text) => TextRange::of_selection(&shape, text),
            None => Ok(TextRange::all(&shape)),
        }
    }
}

fn add_selection(library: &mut Library) {
    library.class::<Selection>("Selection", |class| {
        common(class);
        class
            .get("Type As PpSelectionType", |_, this| Ok(Value::Long(this.kind()?)))
            .get("SlideRange As SlideRange", |_, this| {
                let keys = this.0.editor(|editor| {
                    let chosen = editor.selected_slides().to_vec();
                    let all = if chosen.is_empty() { editor.slide().into_iter().collect() } else { chosen };
                    let of = |slide: &usize| SheetKey::of(editor.document(), SheetRef::Slide(*slide));
                    all.iter().filter_map(of).collect::<Vec<_>>()
                })?;
                Ok(slides::range(&this.0, keys).into())
            })
            .get("ShapeRange As ShapeRange", |_, this| {
                let (place, shapes) = this.shapes()?;
                // A shape of a group gives its group.
                let sheet = place.get()?;
                let mut outer: Vec<u32> = Vec::new();
                for id in shapes {
                    let id = sheet.path(id).first().map_or(id, |shape| shape.id);
                    if !outer.contains(&id) {
                        outer.push(id);
                    }
                }
                Ok(range::of_shapes(&place, outer.into_iter().map(ShapeOf::Shape).collect()).into())
            })
            .get("HasChildShapeRange As Boolean", |_, this| {
                let Ok((place, shapes)) = this.shapes() else { return Ok(Value::FALSE) };
                let sheet = place.get()?;
                Ok(Value::Boolean(shapes.iter().any(|id| sheet.path(*id).len() > 1)))
            })
            .get("ChildShapeRange As ShapeRange", |_, this| {
                let (place, shapes) = this.shapes()?;
                let sheet = place.get()?;
                let inner: Vec<ShapeOf> =
                    shapes.into_iter().filter(|id| sheet.path(*id).len() > 1).map(ShapeOf::Shape).collect();
                if inner.is_empty() {
                    return Err(failed(
                        "Selection.ChildShapeRange : Invalid request.  No shape in a group is selected.",
                    ));
                }
                Ok(range::of_shapes(&place, inner).into())
            })
            .get("TextRange As TextRange", |_, this| Ok(Object::new(this.text()?).into()))
            .get("TextRange2 As TextRange2", |_, this| {
                let text = this.text()?;
                let (start, length) = text.extent()?;
                let of: Rc<dyn DrawnObject> = Rc::new(text.shape.clone());
                Ok(Object::new(TextRange2::all(of).part(start, length)).into())
            })
            .method("Copy", |_, this| {
                let clip = this.0.editor(|editor| match editor.selection().shapes.is_empty() {
                    true => editor.copy_slides(),
                    false => editor.copy(),
                })?;
                *this.0.app.0.clip.borrow_mut() = clip.map(Rc::new);
                Ok(())
            })
            .method("Cut", |_, this| {
                let clip = this.0.edit(|editor| match editor.selection().shapes.is_empty() {
                    true => editor.cut_slides(),
                    false => editor.cut(),
                })?;
                *this.0.app.0.clip.borrow_mut() = clip.map(Rc::new);
                Ok(())
            })
            .method("Delete", |_, this| {
                this.0
                    .edit(|editor| match (editor.selection().text, editor.selection().shapes.is_empty()) {
                        (Some(_), _) => editor.delete(),
                        (None, true) => editor.delete_slides(),
                        (None, false) => editor.delete_shapes(),
                    })
                    .map(drop)
            })
            .method("Unselect", |_, this| this.0.editor(|editor| editor.select(Chosen::default())));
    });
}

pub(crate) fn add(library: &mut Library) {
    add_windows(library);
    add_view(library);
    add_selection(library);
}
