//! Shows: their settings, and the ones that run.

use crate::place::{DeckPlace, SheetPlace};
use crate::powerpoint::{failed, not_found, out_of_range};
use crate::{
    application, common, count, host_object, keep, listed, place_of, presentations, slides, state, values_of, Member,
    PowerPoint, Show, ShowRequest, ShowState, LIBRARY,
};
use ferroui_drawingml::color::{ColorMap, DrawingColor};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::{ShapeProperties, ShapeStyle};
use ferroui_drawingml::theme::Theme;
use ferroui_presentation::model::CustomShow;
use ferroui_presentation::show::{ShowKind, ShowSettings, ShowSlides};
use ferroui_visualbasic_host::drawing::{ColorFormat, DrawnObject};
use ferroui_visualbasic_runtime::{Array, Call, Fault, Library, Object, Outcome, Type, Value};
use std::rc::Rc;
use std::sync::Arc;

/// An object that belongs to a presentation.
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
    Settings "SlideShowSettings", presentations::object;
    NamedShows "NamedSlideShows", settings;
    Window "SlideShowWindow", presentations::object;
    View "SlideShowView", window;
}

/// `NamedSlideShow`, by its number in the file.
struct NamedShow(DeckPlace, u32);
host_object!(NamedShow, "NamedSlideShow", |this, other| this.1 == other.1 && this.0.is(&other.0));

impl Member for NamedShow {
    fn app(&self) -> &PowerPoint {
        &self.0.app
    }

    fn parent(&self) -> Object {
        Object::new(NamedShows(self.0.clone()))
    }
}

/// `SlideShowWindows`
struct Windows(PowerPoint);
host_object!(Windows, "SlideShowWindows");

impl Member for Windows {
    fn app(&self) -> &PowerPoint {
        &self.0
    }

    fn parent(&self) -> Object {
        application::object(&self.0)
    }
}

pub(crate) fn settings(deck: &DeckPlace) -> Object {
    Object::new(Settings(deck.clone()))
}

pub(crate) fn window(deck: &DeckPlace) -> Object {
    Object::new(Window(deck.clone()))
}

pub(crate) fn all(app: &PowerPoint) -> Object {
    Object::new(Windows(app.clone()))
}

impl Settings {
    fn get(&self) -> Outcome<ShowSettings> {
        self.0.read(|document| document.show_properties().as_ref().map(ShowSettings::read).unwrap_or_default())
    }

    fn change(&self, change: impl FnOnce(&mut ShowSettings)) -> Outcome<()> {
        let mut own = self.get()?;
        change(&mut own);
        self.0.change(|document| {
            document.set_show_properties(Some(own.write()));
            Ok(())
        })
    }

    fn shows(&self) -> Outcome<Vec<CustomShow>> {
        self.0.read(|document| document.custom_shows())
    }

    /// The first and the last slide of the range, from 1.
    fn range(&self) -> Outcome<(u32, u32)> {
        let kept = |name| self.kept(name);
        let last = self.0.slide_count()? as u32;
        Ok(match self.get()?.slides {
            ShowSlides::Range(first, last) => (first, last),
            _ => (kept("StartingSlide").unwrap_or(1), kept("EndingSlide").unwrap_or(last)),
        })
    }

    /// The ends of a range are kept while the show has all slides: macros often set the kind of the
    /// range after them.
    fn kept(&self, name: &str) -> Option<u32> {
        let key = format!("SlideShowSettings.{}.{name}", self.0.deck.id());
        self.0.app.0.kept.borrow().get(&key).and_then(|value| value.to_i32().ok()).map(|value| value as u32)
    }

    fn set_range(&self, name: &str, slide: i32) -> Outcome<()> {
        let count = self.0.slide_count()?;
        if usize::try_from(slide).ok().is_none_or(|slide| !(1..=count).contains(&slide)) {
            return Err(out_of_range("SlideShowSettings", slide, count));
        }
        let key = format!("SlideShowSettings.{}.{name}", self.0.deck.id());
        self.0.app.0.kept.borrow_mut().insert(key, Value::Long(slide));
        let own = self.get()?.slides;
        if let ShowSlides::Range(first, last) = own {
            let slide = slide as u32;
            let new =
                if name == "StartingSlide" { ShowSlides::Range(slide, last) } else { ShowSlides::Range(first, slide) };
            self.change(|own| own.slides = new)?;
        }
        Ok(())
    }

    fn run(&self) -> Outcome {
        let own = self.get()?;
        let start = match own.slides {
            ShowSlides::All => 0,
            ShowSlides::Range(first, _) => first.saturating_sub(1) as usize,
            ShowSlides::Custom(id) => {
                let show = self.shows()?.into_iter().find(|show| show.id == id);
                let first = show.and_then(|show| show.slides.first().cloned());
                self.0
                    .read(|document| {
                        (0..document.slide_count()).find(|at| first.as_ref() == Some(&document.slide(*at).uri))
                    })?
                    .unwrap_or(0)
            }
        };
        self.0.deck.start_show(&ShowRequest { start }).map_err(failed)?;
        Ok(window(&self.0).into())
    }
}

/// The color of the pen, for `PointerColor`.
impl DrawnObject for Settings {
    fn library(&self) -> &'static str {
        LIBRARY
    }

    fn application(&self) -> Object {
        application::object(&self.0.app)
    }

    fn parent(&self) -> Object {
        settings(&self.0)
    }

    fn theme(&self) -> Outcome<(Rc<Theme>, ColorMap)> {
        self.0.theme()
    }

    fn properties(&self) -> Outcome<(ShapeProperties, Option<ShapeStyle>)> {
        let color = self.get()?.pen.unwrap_or_else(|| DrawingColor::rgb(0xFF_0000));
        Ok((ShapeProperties { fill: Some(Fill::Solid(color)), ..ShapeProperties::default() }, None))
    }

    fn change(&self, change: &mut dyn FnMut(&mut ShapeProperties)) -> Outcome<()> {
        let (mut own, _) = DrawnObject::properties(self)?;
        change(&mut own);
        let Some(Fill::Solid(color)) = own.fill else { return Ok(()) };
        Settings::change(self, |own| own.pen = Some(color))
    }
}

/// The color of the pen, which is a property of the presentation.
fn pen_color(deck: &DeckPlace) -> Object {
    let of: Rc<dyn DrawnObject> = Rc::new(Settings(deck.clone()));
    Object::new(ColorFormat::new(
        &of,
        |own| match own.properties()?.0.fill {
            Some(Fill::Solid(color)) => Ok(Some(color)),
            _ => Ok(None),
        },
        |own, color| own.change(&mut |look| look.fill = Some(Fill::Solid(color.clone()))),
    ))
}

fn add_settings(library: &mut Library) {
    library.class::<Settings>("SlideShowSettings", |class| {
        common(class);
        class
            .function("Run As SlideShowWindow", |_, this| this.run())
            .get("NamedSlideShows As NamedSlideShows", |_, this| Ok(Object::new(NamedShows(this.0.clone())).into()))
            .get("PointerColor As ColorFormat", |_, this| Ok(pen_color(&this.0).into()))
            .get("StartingSlide As Long", |_, this| Ok(Value::Long(this.range()?.0 as i32)))
            .set("StartingSlide(Value As Long)", |call, this| {
                let slide = call.long(0)?;
                this.set_range("StartingSlide", slide)
            })
            .get("EndingSlide As Long", |_, this| Ok(Value::Long(this.range()?.1 as i32)))
            .set("EndingSlide(Value As Long)", |call, this| {
                let slide = call.long(0)?;
                this.set_range("EndingSlide", slide)
            })
            .get("RangeType As PpSlideShowRangeType", |_, this| {
                Ok(Value::Long(match this.get()?.slides {
                    ShowSlides::All => 1,
                    ShowSlides::Range(..) => 2,
                    ShowSlides::Custom(_) => 3,
                }))
            })
            .set("RangeType(Value As PpSlideShowRangeType)", |call, this| {
                let slides = match call.long(0)? {
                    1 => ShowSlides::All,
                    2 => {
                        let (first, last) = this.range()?;
                        ShowSlides::Range(first, last)
                    }
                    3 => match (this.get()?.slides, this.shows()?.first()) {
                        (own @ ShowSlides::Custom(_), _) => own,
                        (_, Some(show)) => ShowSlides::Custom(show.id),
                        _ => {
                            return Err(failed(
                                "SlideShowSettings.RangeType : Invalid request.  There is no custom show.",
                            ))
                        }
                    },
                    _ => return Err(Fault::argument()),
                };
                Settings::change(this, |own| own.slides = slides)
            })
            .get("SlideShowName As String", |_, this| {
                let ShowSlides::Custom(id) = this.get()?.slides else { return Ok(Value::text("")) };
                Ok(Value::text(
                    this.shows()?.into_iter().find(|show| show.id == id).map(|show| show.name).unwrap_or_default(),
                ))
            })
            .set("SlideShowName(Value As String)", |call, this| {
                let name = call.string(0)?;
                let show = this.shows()?.into_iter().find(|show| show.name.eq_ignore_ascii_case(&name));
                let id = show.ok_or_else(|| not_found("NamedSlideShows", &name))?.id;
                Settings::change(this, |own| own.slides = ShowSlides::Custom(id))
            })
            .get("ShowType As PpSlideShowType", |_, this| {
                Ok(Value::Long(match this.get()?.kind {
                    ShowKind::Presented => 1,
                    ShowKind::Browsed => 2,
                    ShowKind::Kiosk => 3,
                }))
            })
            .set("ShowType(Value As PpSlideShowType)", |call, this| {
                let kind = match call.long(0)? {
                    1 => ShowKind::Presented,
                    2 | 4 => ShowKind::Browsed,
                    3 => ShowKind::Kiosk,
                    _ => return Err(Fault::argument()),
                };
                Settings::change(this, |own| own.kind = kind)
            })
            .get("AdvanceMode As PpSlideShowAdvanceMode", |_, this| {
                Ok(Value::Long(if this.get()?.uses_timings { 2 } else { 1 }))
            })
            .set("AdvanceMode(Value As PpSlideShowAdvanceMode)", |call, this| {
                let uses_timings = call.long(0)? != 1;
                Settings::change(this, |own| own.uses_timings = uses_timings)
            });
        type Flag = fn(&mut ShowSettings) -> &mut bool;
        let flags: [(&str, Flag); 3] = [
            ("LoopUntilStopped", |own| &mut own.is_looped),
            ("ShowWithAnimation", |own| &mut own.has_animation),
            ("ShowWithNarration", |own| &mut own.has_narration),
        ];
        for (name, flag) in flags {
            use ferroui_visualbasic_runtime::CallKind;
            class.member(CallKind::Get, format!("{name} As MsoTriState"), move |call| {
                Ok(state(*flag(&mut crate::this::<Settings>(call)?.get()?)))
            });
            class.member(CallKind::Let, format!("{name}(Value As MsoTriState)"), move |call| {
                let is_on = call.flag(0)?;
                Settings::change(crate::this::<Settings>(call)?, |own| *flag(own) = is_on).map(|()| Value::Empty)
            });
        }
        keep(
            class,
            &[
                ("ShowScrollbar", "MsoTriState", 0),
                ("ShowMediaControls", "MsoTriState", -1),
                ("ShowPresenterView", "MsoTriState", -1),
            ],
        );
    });
}

impl NamedShow {
    fn get(&self) -> Outcome<CustomShow> {
        let all = self.0.read(|document| document.custom_shows())?;
        all.into_iter()
            .find(|show| show.id == self.1)
            .ok_or_else(|| failed("NamedSlideShow (unknown member) : Object does not exist."))
    }
}

fn add_named(library: &mut Library) {
    library.class::<NamedShows>("NamedSlideShows", |class| {
        fn all(this: &NamedShows) -> Outcome<Vec<CustomShow>> {
            this.0.read(|document| document.custom_shows())
        }
        common(class);
        class
            .function("Item(Index) As NamedSlideShow", |call, this| {
                let all = all(this)?;
                let at = place_of(call, 0, "NamedSlideShows", all.len(), |at| all[at].name.clone())?;
                Ok(Object::new(NamedShow(this.0.clone(), all[at].id)).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(all(this)?.len())))
            .function("Add(Name As String, safeArrayOfSlideIDs) As NamedSlideShow", |call, this| {
                let (name, ids, mut all) = (call.string(0)?, values_of(call, 1)?, all(this)?);
                let mut parts: Vec<Arc<str>> = Vec::new();
                for id in ids {
                    let id = u32::try_from(id.to_i32()?).map_err(|_| Fault::argument())?;
                    let part =
                        this.0.read(|document| document.index_of(id).map(|at| document.slide(at).uri.clone()))?;
                    parts.push(part.ok_or_else(|| failed(format_args!("There is no slide with the number {id}.")))?);
                }
                if all.iter().any(|show| show.name.eq_ignore_ascii_case(&name)) {
                    return Err(failed(
                        "NamedSlideShows.Add : Invalid request.  There is a show with this name already.",
                    ));
                }
                let id = all.iter().map(|show| show.id + 1).max().unwrap_or(0);
                all.push(CustomShow { name, id, slides: parts });
                this.0.edit(|editor| editor.set_custom_shows(&all))?;
                Ok(Object::new(NamedShow(this.0.clone(), id)).into())
            })
            .items(|_, this| {
                let one = |show: CustomShow| Object::new(NamedShow(this.0.clone(), show.id)).into();
                Ok(listed(all(this)?.into_iter().map(one).collect()))
            });
    });
    library.class::<NamedShow>("NamedSlideShow", |class| {
        common(class);
        class
            .get("Name As String", |_, this| Ok(Value::text(this.get()?.name)))
            .get("Count As Long", |_, this| Ok(count(this.get()?.slides.len())))
            .get("SlideIDs As Variant", |_, this| {
                let show = this.get()?;
                let ids = this.0.read(|document| {
                    let id = |uri: &Arc<str>| {
                        let at = (0..document.slide_count()).find(|at| document.slide(*at).uri == *uri)?;
                        document.slide_id(at)
                    };
                    show.slides.iter().filter_map(id).map(|id| Value::Long(id as i32)).collect::<Vec<_>>()
                })?;
                // The list of PowerPoint begins at 1 behind an empty place.
                let all = std::iter::once(Value::Long(0)).chain(ids).collect();
                Ok(Value::Array(Rc::new(Array::list(Type::Long, all))))
            })
            .method("Delete", |_, this| {
                let all: Vec<CustomShow> = this.0.read(|document| document.custom_shows())?;
                let rest: Vec<CustomShow> = all.into_iter().filter(|show| show.id != this.1).collect();
                this.0.edit(|editor| editor.set_custom_shows(&rest)).map(drop)
            });
    });
}

fn add_windows(library: &mut Library) {
    fn shown(app: &PowerPoint) -> Vec<DeckPlace> {
        let decks = app.host().decks().into_iter().filter(|deck| deck.show().is_some());
        decks.map(|deck| DeckPlace { app: app.clone(), deck }).collect()
    }
    library.class::<Windows>("SlideShowWindows", |class| {
        common(class);
        class
            .function("Item(Index As Long) As SlideShowWindow", |call, this| {
                let (index, all) = (call.long(0)?, shown(&this.0));
                let own = usize::try_from(index - 1).ok().and_then(|at| all.get(at));
                Ok(window(own.ok_or_else(|| out_of_range("SlideShowWindows", index, all.len()))?).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(shown(&this.0).len())))
            .items(|_, this| Ok(listed(shown(&this.0).iter().map(|own| window(own).into()).collect())));
    });
    library.class::<Window>("SlideShowWindow", |class| {
        common(class);
        class
            .get("Presentation As Presentation", |_, this| Ok(presentations::object(&this.0).into()))
            .get("View As SlideShowView", |_, this| Ok(Object::new(View(this.0.clone())).into()))
            .get("IsFullScreen As MsoTriState", |_, this| {
                Ok(state(Settings(this.0.clone()).get()?.kind != ShowKind::Browsed))
            })
            .get("Active As MsoTriState", |_, this| Ok(state(this.0.deck.show().is_some())))
            .method("Activate", |_, _| Ok(()));
        keep(
            class,
            &[("Left", "Single", 0), ("Top", "Single", 0), ("Width", "Single", 960), ("Height", "Single", 540)],
        );
    });
}

impl View {
    fn show(&self) -> Outcome<Rc<dyn Show>> {
        let show = self.0.deck.show();
        show.ok_or_else(|| failed("SlideShowView (unknown member) : Object does not exist.  The show is over."))
    }

    fn sheet(&self, slide: usize) -> Outcome<SheetPlace> {
        Ok(self.0.sheet(self.0.slide_key(slide)?))
    }
}

/// The numbers of `PpSlideShowState`.
const STATES: [(ShowState, i32); 5] = [
    (ShowState::Running, 1),
    (ShowState::Paused, 2),
    (ShowState::Black, 3),
    (ShowState::White, 4),
    (ShowState::Done, 5),
];

fn add_view(library: &mut Library) {
    fn slide(call: &mut Call<'_>, this: &View) -> Outcome<usize> {
        let (index, count) = (call.long(0)?, this.0.slide_count()?);
        let at = usize::try_from(index - 1).ok().filter(|at| *at < count);
        at.ok_or_else(|| out_of_range("SlideShowView", index, count))
    }
    library.class::<View>("SlideShowView", |class| {
        common(class);
        class
            .get("Slide As Slide", |_, this| {
                let slide = this.show()?.slide();
                let slide = slide
                    .ok_or_else(|| failed("SlideShowView.Slide : Invalid request.  No slide is currently in view."))?;
                Ok(slides::object(&this.sheet(slide)?).into())
            })
            .get("LastSlideViewed As Slide", |_, this| {
                let show = this.show()?;
                let slide = show.last_viewed().or_else(|| show.slide());
                let slide = slide.ok_or_else(|| failed("SlideShowView.LastSlideViewed : There is no such slide."))?;
                Ok(slides::object(&this.sheet(slide)?).into())
            })
            .get("CurrentShowPosition As Long", |_, this| Ok(count(this.show()?.position())))
            .method("Next", |_, this| {
                this.show()?.next();
                Ok(())
            })
            .method("Previous", |_, this| {
                this.show()?.previous();
                Ok(())
            })
            .method("First", |_, this| {
                this.show()?.first();
                Ok(())
            })
            .method("Last", |_, this| {
                this.show()?.last();
                Ok(())
            })
            .method("GotoSlide(Index As Long, [ResetSlide As MsoTriState = -1])", |call, this| {
                let (slide, resets) = (slide(call, this)?, call.flag_or(1, true)?);
                this.show()?.go_to(slide, resets);
                Ok(())
            })
            .method("Exit", |_, this| {
                this.show()?.exit();
                Ok(())
            })
            .get("State As PpSlideShowState", |_, this| {
                let own = this.show()?.state();
                Ok(Value::Long(STATES.iter().find(|known| known.0 == own).map_or(1, |known| known.1)))
            })
            .set("State(Value As PpSlideShowState)", |call, this| {
                let number = call.long(0)?;
                let own = STATES.iter().find(|known| known.1 == number).ok_or_else(Fault::argument)?;
                this.show()?.set_state(own.0);
                Ok(())
            })
            .get("PointerType As PpSlideShowPointerType", |_, this| Ok(Value::Long(this.show()?.pointer())))
            .set("PointerType(Value As PpSlideShowPointerType)", |call, this| {
                let pointer = call.long(0)?;
                this.show()?.set_pointer(pointer);
                Ok(())
            })
            .get("PointerColor As ColorFormat", |_, this| Ok(pen_color(&this.0).into()))
            .function("GetClickCount As Long", |_, this| Ok(count(this.show()?.clicks().0)))
            .function("GetClickIndex As Long", |_, this| Ok(count(this.show()?.clicks().1)))
            .method("GotoClick(Index As Long)", |call, this| {
                let click = usize::try_from(call.long(0)?).map_err(|_| Fault::argument())?;
                this.show()?.go_to_click(click);
                Ok(())
            })
            .get("SlideElapsedTime As Single", |_, this| Ok(Value::Single(this.show()?.elapsed().0 as f32)))
            .get("PresentationElapsedTime As Single", |_, this| Ok(Value::Single(this.show()?.elapsed().1 as f32)))
            .method("ResetSlideTime", |_, this| {
                this.show()?.reset_time();
                Ok(())
            })
            .method("EraseDrawing", |_, this| {
                this.show()?.erase();
                Ok(())
            })
            .method("GotoNamedShow(SlideShowName As String)", |call, this| {
                let name = call.string(0)?;
                this.show()?.go_to_show(&name).map_err(failed)
            })
            .method("EndNamedShow", |_, this| {
                this.show()?.exit();
                Ok(())
            })
            .get("IsNamedShow As MsoTriState", |_, this| {
                Ok(state(matches!(Settings(this.0.clone()).get()?.slides, ShowSlides::Custom(_))))
            })
            .get("SlideShowName As String", |_, this| {
                let settings = Settings(this.0.clone());
                let ShowSlides::Custom(id) = settings.get()?.slides else { return Ok(Value::text("")) };
                let show = settings.shows()?.into_iter().find(|show| show.id == id);
                Ok(Value::text(show.map(|show| show.name).unwrap_or_default()))
            })
            .get("AdvanceMode As PpSlideShowAdvanceMode", |_, this| {
                Ok(Value::Long(if Settings(this.0.clone()).get()?.uses_timings { 2 } else { 1 }))
            })
            .get("Zoom As Long", |_, _| Ok(Value::Long(100)));
        keep(class, &[("AcceleratorsEnabled", "MsoTriState", -1), ("MediaControlsVisible", "MsoTriState", 0)]);
    });
}

pub(crate) fn add(library: &mut Library) {
    add_settings(library);
    add_named(library);
    add_windows(library);
    add_view(library);
}
