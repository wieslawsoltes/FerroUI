//! Designs, masters and layouts, with the colors and the fonts of their themes.

use crate::place::{DeckPlace, SheetKey, SheetPlace};
use crate::powerpoint::{failed, only_for};
use crate::{common, count, host_object, listed, place_of, presentations, slides, state, text, Member, PowerPoint};
use ferroui_drawingml::color::{ColorScheme, Rgba, SchemeColor, SchemeSlot};
use ferroui_drawingml::theme::{FontScheme, Theme};
use ferroui_openxml::Element;
use ferroui_presentation::model::{Presentation, SheetRef, ThemeFile};
use ferroui_visualbasic_host::drawing::{color_number, rgb_of_number};
use ferroui_visualbasic_runtime::{Fault, Library, Object, Outcome, Value};
use std::sync::Arc;

/// `Design`: a master with its layouts.
#[derive(Clone)]
pub(crate) struct Design(SheetPlace);
host_object!(Design, "Design", |this, other| this.0.is(&other.0));

impl Member for Design {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        presentations::object(&self.0.deck)
    }
}

/// `Designs`
struct Designs(DeckPlace);
host_object!(Designs, "Designs");

impl Member for Designs {
    fn app(&self) -> &PowerPoint {
        &self.0.app
    }

    fn parent(&self) -> Object {
        presentations::object(&self.0)
    }
}

/// `Master`: that of slides, of notes or of handouts.
struct Master(SheetPlace);
host_object!(Master, "Master", |this, other| this.0.is(&other.0));

impl Member for Master {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        presentations::object(&self.0.deck)
    }
}

/// `CustomLayouts`: the layouts of a master.
struct CustomLayouts(SheetPlace);
host_object!(CustomLayouts, "CustomLayouts");

impl Member for CustomLayouts {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        of_key(&self.0)
    }
}

/// `CustomLayout`
pub(crate) struct CustomLayout(pub SheetPlace);
host_object!(CustomLayout, "CustomLayout", |this, other| this.0.is(&other.0));

impl Member for CustomLayout {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        master_index(&self.0)
            .and_then(|index| master(&self.0.deck, index))
            .unwrap_or_else(|_| slides::all(&self.0.deck))
    }
}

fn gone() -> Fault {
    failed("Design (unknown member) : Object does not exist.")
}

/// The place of the master that a sheet belongs to, from 0.
fn master_index(place: &SheetPlace) -> Outcome<usize> {
    match place.view()? {
        SheetRef::Master(index) | SheetRef::Layout(index, _) => Ok(index),
        SheetRef::Slide(_) => slides::master_of(place),
        _ => Err(only_for("a slide")),
    }
}

fn master_place(deck: &DeckPlace, index: usize) -> Outcome<SheetPlace> {
    let key = deck.read(|document| SheetKey::of(document, SheetRef::Master(index)))?;
    Ok(deck.sheet(key.ok_or_else(gone)?))
}

pub(crate) fn design(deck: &DeckPlace, master: usize) -> Outcome<Object> {
    Ok(Object::new(Design(master_place(deck, master)?)))
}

pub(crate) fn designs(deck: &DeckPlace) -> Object {
    Object::new(Designs(deck.clone()))
}

pub(crate) fn master(deck: &DeckPlace, index: usize) -> Outcome<Object> {
    Ok(of_key(&master_place(deck, index)?))
}

/// The object of a master of any kind.
pub(crate) fn of_key(place: &SheetPlace) -> Object {
    Object::new(Master(place.clone()))
}

pub(crate) fn layout(place: &SheetPlace) -> Object {
    Object::new(CustomLayout(place.clone()))
}

/// The theme of a sheet, by the master that has it.
fn change_theme(place: &SheetPlace, change: impl FnOnce(&mut Theme)) -> Outcome<()> {
    let index = master_index(place)?;
    place.deck.change(|document| {
        document.change_theme(index, change);
        Ok(())
    })
}

impl Design {
    fn index(&self) -> Outcome<usize> {
        master_index(&self.0)
    }

    /// Gives slides this design, also those of another presentation.
    pub fn apply(&self, deck: &DeckPlace, slides: &[usize]) -> Outcome<()> {
        let index = self.index()?;
        if self.0.deck.is(deck) {
            return deck.change(|document| {
                for slide in slides {
                    let kind = |document: &Presentation, master: usize, layout: usize| {
                        document.layout(master, layout)?.attribute("type").map(str::to_owned)
                    };
                    let old = document.layout_of(&document.slide(*slide));
                    let old_kind = old.and_then(|(master, layout)| kind(document, master, layout));
                    let layouts = 0..document.layout_count(index);
                    let same = layouts.clone().find(|layout| kind(document, index, *layout) == old_kind);
                    document.set_layout(*slide, index, same.unwrap_or(0));
                }
                Ok(())
            });
        }
        let source = self.0.deck.read(|document| {
            // A presentation with this design alone.
            let mut source = document.clone();
            source.delete_slides(&(0..document.slide_count()).collect::<Vec<_>>());
            (0..document.master_count()).rev().filter(|other| *other != index).for_each(|other| {
                source.delete_master(other);
            });
            source
        })?;
        deck.edit(|editor| editor.on_slides(slides, |editor| editor.apply_design(&source, true))).map(drop)
    }
}

/// The name of a master: that of its theme.
fn name_of(document: &Presentation, master: usize) -> String {
    let sheet = document.master(master);
    let name = sheet.map(|sheet| sheet.name.clone()).filter(|name| !name.is_empty());
    name.unwrap_or_else(|| document.theme(master).name().to_owned())
}

fn layout_keys(place: &SheetPlace) -> Outcome<Vec<(SheetKey, String)>> {
    let master = master_index(place)?;
    place.deck.read(|document| {
        (0..document.layout_count(master))
            .filter_map(|index| {
                let view = SheetRef::Layout(master, index);
                Some((SheetKey::of(document, view)?, document.sheet(view)?.name.clone()))
            })
            .collect()
    })
}

fn add_designs(library: &mut Library) {
    library.class::<Designs>("Designs", |class| {
        common(class);
        class
            .function("Item(Index) As Design", |call, this| {
                let names = this.0.read(|document| {
                    (0..document.master_count()).map(|index| name_of(document, index)).collect::<Vec<_>>()
                })?;
                let at = place_of(call, 0, "Designs", names.len(), |at| names[at].clone())?;
                Ok(design(&this.0, at)?.into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(this.0.read(Presentation::master_count)?)))
            .function("Add(designName As String, [Index As Long]) As Design", |call, this| {
                let name = call.string(0)?;
                let index = this.0.edit(|editor| {
                    let is_done =
                        editor.on_sheet(SheetRef::Master(0), Default::default(), |editor| editor.insert_master());
                    is_done.then(|| editor.document().master_count() - 1)
                })?;
                let index = index.ok_or_else(|| failed("Designs.Add : The design could not be added."))?;
                this.0.change(|document| {
                    document.change_master(index, |sheet| sheet.name.clone_from(&name));
                    document.change_theme(index, |theme| theme.set_name(&name));
                    Ok(())
                })?;
                Ok(design(&this.0, index)?.into())
            })
            .function("Load(TemplateName As String, [Index As Long]) As Design", |call, this| {
                let path = call.string(0)?;
                let source = presentations::read_presentation(call.machine, &path)?;
                let index = this.0.change(|document| {
                    let index = document.master_count();
                    document.add_design(&source, 0);
                    Ok(index)
                })?;
                Ok(design(&this.0, index)?.into())
            })
            .function("Clone(pOriginal As Design, [Index As Long]) As Design", |call, this| {
                let object = call.object(0)?;
                let original = object.downcast::<Design>().ok_or_else(Fault::mismatch)?;
                let (from, source) = (original.index()?, original.0.deck.read(Presentation::clone)?);
                let index = this.0.change(|document| {
                    let index = document.master_count();
                    document.add_design(&source, from);
                    Ok(index)
                })?;
                Ok(design(&this.0, index)?.into())
            })
            .items(|_, this| {
                let all = 0..this.0.read(Presentation::master_count)?;
                Ok(listed(all.map(|index| Ok(design(&this.0, index)?.into())).collect::<Outcome<_>>()?))
            });
    });
    library.class::<Design>("Design", |class| {
        common(class);
        class
            .get("Name As String", |_, this| {
                let index = this.index()?;
                Ok(Value::text(this.0.deck.read(|document| name_of(document, index))?))
            })
            .set("Name(Value As String)", |call, this| {
                let name = call.string(0)?;
                this.0.change(|sheet| sheet.name.clone_from(&name))?;
                change_theme(&this.0, |theme| theme.set_name(&name))
            })
            .get("Index As Long", |_, this| Ok(count(this.index()? + 1)))
            .get("SlideMaster As Master", |_, this| Ok(of_key(&this.0).into()))
            .get("HasTitleMaster As MsoTriState", |_, _| Ok(state(false)))
            .get("Preserved As MsoTriState", |_, this| {
                Ok(state(this.0.get()?.attribute("preserve").is_some_and(|value| matches!(value, "1" | "true"))))
            })
            .set("Preserved(Value As MsoTriState)", |call, this| {
                let is_kept = call.flag(0)?;
                this.0.change(|sheet| sheet.set_attribute("preserve", is_kept.then_some("1")))
            })
            .method("Delete", |_, this| {
                let index = this.index()?;
                let is_done = this.0.deck.change(|document| Ok(document.delete_master(index)))?;
                is_done.then_some(()).ok_or_else(|| failed("Design.Delete : Invalid request.  The design is in use."))
            })
            .method("MoveTo(toPos As Long)", |call, this| {
                // The order of the designs is that in which the file has them.
                let (to, all) = (call.long(0)?, this.0.deck.read(Presentation::master_count)?);
                let is_known = usize::try_from(to).is_ok_and(|to| (1..=all).contains(&to));
                if is_known {
                    Ok(())
                } else {
                    Err(crate::powerpoint::out_of_range("Designs", to, all))
                }
            });
    });
}

fn add_masters(library: &mut Library) {
    library.class::<Master>("Master", |class| {
        common(class);
        slides::add_sheet_members(class, |this: &Master| Ok(this.0.clone()));
        class
            .get("Name As String", |_, this| {
                let name = this.0.get()?.name.clone();
                Ok(Value::text(match (&this.0.key, name.is_empty()) {
                    (_, false) => name,
                    (SheetKey::NotesMaster, _) => "Notes Master".into(),
                    (SheetKey::HandoutMaster, _) => "Handout Master".into(),
                    // A master has the name of its theme.
                    _ => {
                        let SheetRef::Master(index) = this.0.view()? else { return Ok(Value::text("Slide Master")) };
                        this.0.deck.read(|document| name_of(document, index))?
                    }
                }))
            })
            .set("Name(Value As String)", |call, this| {
                let name = call.string(0)?;
                this.0.change(|sheet| sheet.name = name)
            })
            .get("Width As Single", |_, this| Ok(size_of(&this.0)?.0))
            .get("Height As Single", |_, this| Ok(size_of(&this.0)?.1))
            .get("Design As Design", |_, this| Ok(Object::new(Design(this.0.clone())).into()))
            .get("CustomLayouts As CustomLayouts", |_, this| Ok(Object::new(CustomLayouts(this.0.clone())).into()))
            .get("Theme As OfficeTheme", |_, this| Ok(Object::new(OfficeTheme(this.0.clone())).into()))
            .get("TextStyles As TextStyles", |_, this| Ok(text::styles(&this.0).into()))
            .get("BackgroundStyle As MsoBackgroundStyleIndex", |_, this| {
                Ok(Value::Long(slides::background_style(&this.0)?))
            })
            .method("Delete", |_, this| {
                let index = master_index(&this.0)?;
                let is_done = this.0.deck.change(|document| Ok(document.delete_master(index)))?;
                is_done.then_some(()).ok_or_else(|| failed("Master.Delete : Invalid request.  The master is in use."))
            });
    });
    library.class::<CustomLayouts>("CustomLayouts", |class| {
        common(class);
        class
            .function("Item(Index) As CustomLayout", |call, this| {
                let all = layout_keys(&this.0)?;
                let at = place_of(call, 0, "CustomLayouts", all.len(), |at| all[at].1.clone())?;
                Ok(layout(&this.0.deck.sheet(all[at].0.clone())).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(layout_keys(&this.0)?.len())))
            .function("Add(Index As Long) As CustomLayout", |call, this| {
                let (index, master, all) = (call.long(0)?, master_index(&this.0)?, layout_keys(&this.0)?.len());
                let at = usize::try_from(index - 1).ok().filter(|at| *at <= all);
                let at = at.ok_or_else(|| crate::powerpoint::out_of_range("CustomLayouts", index, all + 1))?;
                let key = this.0.deck.edit(|editor| {
                    let view = SheetRef::Master(master);
                    editor.on_sheet(view, Default::default(), |editor| {
                        editor.insert_layout().then(|| SheetKey::of(editor.document(), editor.view()))
                    })
                })?;
                let key = key.flatten().ok_or_else(|| failed("CustomLayouts.Add : The layout could not be added."))?;
                let place = this.0.deck.sheet(key);
                move_layout(&place, at)?;
                Ok(layout(&place).into())
            })
            .items(|_, this| {
                let all = layout_keys(&this.0)?;
                Ok(listed(all.into_iter().map(|(key, _)| layout(&this.0.deck.sheet(key)).into()).collect()))
            });
    });
    library.class::<CustomLayout>("CustomLayout", |class| {
        common(class);
        slides::add_sheet_members(class, |this: &CustomLayout| Ok(this.0.clone()));
        class
            .get("Name As String", |_, this| Ok(Value::text(&*this.0.get()?.name)))
            .set("Name(Value As String)", |call, this| {
                let name = call.string(0)?;
                this.0.change(|sheet| sheet.name = name)
            })
            .get("MatchingName As String", |_, this| {
                Ok(Value::text(this.0.get()?.attribute("matchingName").unwrap_or_default()))
            })
            .set("MatchingName(Value As String)", |call, this| {
                let name = call.string(0)?;
                this.0.change(|sheet| sheet.set_attribute("matchingName", Some(&*name).filter(|name| !name.is_empty())))
            })
            .get("Index As Long", |_, this| Ok(count(layout_index(&this.0)?.1 + 1)))
            .get("Width As Single", |_, this| Ok(size_of(&this.0)?.0))
            .get("Height As Single", |_, this| Ok(size_of(&this.0)?.1))
            .get("Design As Design", |_, this| Ok(design(&this.0.deck, master_index(&this.0)?)?.into()))
            .get("Preserved As MsoTriState", |_, this| {
                Ok(state(this.0.get()?.attribute("preserve").is_some_and(|value| matches!(value, "1" | "true"))))
            })
            .set("Preserved(Value As MsoTriState)", |call, this| {
                let is_kept = call.flag(0)?;
                this.0.change(|sheet| sheet.set_attribute("preserve", is_kept.then_some("1")))
            })
            .get("FollowMasterBackground As MsoTriState", |_, this| Ok(state(this.0.get()?.background.is_none())))
            .set("FollowMasterBackground(Value As MsoTriState)", |call, this| {
                slides::follow_background(&this.0, call.flag(0)?)
            })
            .get("DisplayMasterShapes As MsoTriState", |_, this| Ok(state(this.0.get()?.shows_master_shapes())))
            .set("DisplayMasterShapes(Value As MsoTriState)", |call, this| {
                let shows = call.flag(0)?;
                this.0.change(|sheet| sheet.set_shows_master_shapes(shows))
            })
            .get("Theme As OfficeTheme", |_, this| Ok(Object::new(OfficeTheme(this.0.clone())).into()))
            .method("Delete", |_, this| {
                let (master, index) = layout_index(&this.0)?;
                let is_done = this.0.deck.change(|document| Ok(document.delete_layout(master, index)))?;
                is_done
                    .then_some(())
                    .ok_or_else(|| failed("CustomLayout.Delete : Invalid request.  The layout is in use."))
            })
            .function("Duplicate As CustomLayout", |_, this| {
                let (master, index) = layout_index(&this.0)?;
                let key = this.0.deck.change(|document| {
                    let copy = document.duplicate_layout(master, index).ok_or_else(|| Fault::error(5))?;
                    SheetKey::of(document, SheetRef::Layout(master, copy)).ok_or_else(|| Fault::error(5))
                })?;
                Ok(layout(&this.0.deck.sheet(key)).into())
            })
            .method("MoveTo(toPos As Long)", |call, this| {
                let (to, all) = (call.long(0)?, layout_index(&this.0)?.0);
                let all = this.0.deck.read(|document| document.layout_count(all))?;
                let at = usize::try_from(to - 1).ok().filter(|at| *at < all);
                move_layout(&this.0, at.ok_or_else(|| crate::powerpoint::out_of_range("CustomLayouts", to, all))?)
            })
            .method("Select", |_, this| {
                let view = this.0.view()?;
                this.0.deck.app.host().activate(&*this.0.deck.deck);
                this.0.deck.editor(|editor| editor.set_view(view))
            });
    });
}

fn size_of(place: &SheetPlace) -> Outcome<(Value, Value)> {
    let view = place.view()?;
    let (width, height) = place.deck.read(|document| document.sheet_size(view))?;
    Ok((crate::points(width), crate::points(height)))
}

/// The master of a layout and the place of the layout in it.
fn layout_index(place: &SheetPlace) -> Outcome<(usize, usize)> {
    match place.view()? {
        SheetRef::Layout(master, layout) => Ok((master, layout)),
        _ => Err(only_for("a layout")),
    }
}

fn move_layout(place: &SheetPlace, to: usize) -> Outcome<()> {
    let (master, from) = layout_index(place)?;
    place.deck.change(|document| {
        document.move_layout(master, from, to);
        Ok(())
    })
}

/// `OfficeTheme`
struct OfficeTheme(SheetPlace);

/// `ThemeColorScheme`
struct ThemeColorScheme(SheetPlace);

/// `ThemeColor`
struct ThemeColor(SheetPlace, SchemeSlot);

/// `ThemeFontScheme`
struct ThemeFontScheme(SheetPlace);

/// `ThemeFonts`: for headings or for texts.
struct ThemeFonts(SheetPlace, bool);

/// `ThemeFont` for a script: Latin, complex or East Asian.
struct ThemeFont(SheetPlace, bool, i32);

/// `ColorScheme`: the colors as they were before there were themes.
struct OldColors(SheetPlace);
host_object!(OldColors, "ColorScheme");

/// `RGBColor`
struct OldColor(SheetPlace, i32);
host_object!(OldColor, "RGBColor");

/// The parts of themes, which belong to the library of Office.
macro_rules! theme_object {
    ($type:ty, $name:literal) => {
        host_object!($type, $name);
        theme_object!($type);
    };
    ($type:ty) => {
        impl Member for $type {
            fn app(&self) -> &PowerPoint {
                self.0.app()
            }

            fn parent(&self) -> Object {
                slides::sheet_object(&self.0)
            }
        }
    };
}
theme_object!(OfficeTheme, "OfficeTheme");
theme_object!(ThemeColorScheme, "ThemeColorScheme");
theme_object!(ThemeColor, "ThemeColor");
theme_object!(ThemeFontScheme, "ThemeFontScheme");
theme_object!(ThemeFonts, "ThemeFonts");
theme_object!(ThemeFont, "ThemeFont");
theme_object!(OldColors);
theme_object!(OldColor);

pub(crate) fn colors(place: &SheetPlace) -> Object {
    Object::new(ThemeColorScheme(place.clone()))
}

pub(crate) fn old_colors(place: &SheetPlace) -> Object {
    Object::new(OldColors(place.clone()))
}

/// The number that macros have for a color.
fn number(color: Rgba) -> i32 {
    let part = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
    color_number(part(color.red) << 16 | part(color.green) << 8 | part(color.blue))
}

fn set_slot(place: &SheetPlace, slot: SchemeSlot, color: i32) -> Outcome<()> {
    change_theme(place, |theme| theme.colors.set_color(slot, Rgba::from_rgb(rgb_of_number(color))))
}

/// The color for a number of `PpColorSchemeIndex`.
pub(crate) fn old_color(index: i32) -> Option<SchemeColor> {
    const COLORS: [SchemeColor; 8] = [
        SchemeColor::Background1,
        SchemeColor::Text1,
        SchemeColor::Background2,
        SchemeColor::Text2,
        SchemeColor::Slot(SchemeSlot::Accent1),
        SchemeColor::Slot(SchemeSlot::Accent2),
        SchemeColor::Slot(SchemeSlot::Hyperlink),
        SchemeColor::Slot(SchemeSlot::FollowedHyperlink),
    ];
    usize::try_from(index - 1).ok().and_then(|index| COLORS.get(index)).copied()
}

/// The slot for a number of `PpColorSchemeIndex`.
fn old_slot(place: &SheetPlace, index: i32) -> Outcome<SchemeSlot> {
    let color = old_color(index).ok_or_else(Fault::argument)?;
    place.context()?.colors.slot(color).ok_or_else(|| Fault::error(5))
}

impl ThemeFont {
    fn read(&self) -> Outcome<String> {
        let (fonts, script) = (self.0.context()?.theme.fonts.clone(), self.2);
        let fonts = if self.1 { fonts.major } else { fonts.minor };
        Ok(match script {
            2 => fonts.complex_script,
            3 => fonts.east_asian,
            _ => fonts.latin,
        })
    }
}

/// Reads a file with a theme, with its colors or with its fonts.
fn read_theme(call: &mut ferroui_visualbasic_runtime::Call<'_>) -> Outcome<Arc<Theme>> {
    let path = call.string(0)?;
    let bytes = presentations::read_file(call.machine, &path)?;
    match ThemeFile::open(bytes.clone()) {
        Ok(ThemeFile::Design(document)) => return Ok(document.theme(0)),
        Ok(ThemeFile::Theme(theme)) => return Ok(theme),
        Err(_) => {}
    }
    let bare = || failed(format_args!("The file {path} is not a theme."));
    let element = Element::parse_bytes(&bytes).map_err(|_| bare())?;
    let mut theme = Theme::default();
    match &*element.local {
        "clrScheme" => theme.set_colors(ColorScheme::read(&element)),
        "fontScheme" => theme.set_fonts(FontScheme::read(&element)),
        _ => return Err(bare()),
    }
    Ok(Arc::new(theme))
}

/// Writes the colors or the fonts of a theme into a file.
fn write_part(call: &mut ferroui_visualbasic_runtime::Call<'_>, element: &Element) -> Outcome<()> {
    let path = call.string(0)?;
    let files = call.machine.environment().files().ok_or_else(|| Fault::error(70))?;
    files.write(&path, &element.to_part())
}

fn add_themes(library: &mut Library) {
    library.class::<OfficeTheme>("OfficeTheme", |class| {
        common(class);
        class
            .get("ThemeColorScheme As ThemeColorScheme", |_, this| Ok(colors(&this.0).into()))
            .get(
                "ThemeFontScheme As ThemeFontScheme",
                |_, this| Ok(Object::new(ThemeFontScheme(this.0.clone())).into()),
            )
            .get("ThemeEffectScheme As Object", |_, _| Err(Fault::error(445)));
    });
    library.class::<ThemeColorScheme>("ThemeColorScheme", |class| {
        common(class);
        class
            .function("Colors(Index As MsoThemeColorSchemeIndex) As ThemeColor", |call, this| {
                let index = call.long(0)?;
                let slot = usize::try_from(index - 1).ok().and_then(|index| SchemeSlot::ALL.get(index));
                Ok(Object::new(ThemeColor(this.0.clone(), *slot.ok_or_else(Fault::argument)?)).into())
            })
            .is_default()
            .get("Count As Long", |_, _| Ok(count(SchemeSlot::ALL.len())))
            .function("GetCustomColor(Name As String) As MsoRGBType", |_, _| Err(Fault::argument()))
            .method("Load(FileName As String)", |call, this| {
                let theme = read_theme(call)?;
                change_theme(&this.0, |own| own.colors = theme.colors.clone())
            })
            .method("Save(FileName As String)", |call, this| {
                let element = this.0.context()?.theme.colors.write();
                write_part(call, &element)
            });
    });
    library.class::<ThemeColor>("ThemeColor", |class| {
        common(class);
        class
            .get("RGB As MsoRGBType", |_, this| Ok(Value::Long(number(this.0.context()?.theme.colors.color(this.1)))))
            .is_default()
            .set("RGB(Value As MsoRGBType)", |call, this| set_slot(&this.0, this.1, call.long(0)?))
            .get("ThemeColorSchemeIndex As MsoThemeColorSchemeIndex", |_, this| Ok(Value::Long(this.1 as i32 + 1)));
    });
    library.class::<ThemeFontScheme>("ThemeFontScheme", |class| {
        common(class);
        class
            .get("MajorFont As ThemeFonts", |_, this| Ok(Object::new(ThemeFonts(this.0.clone(), true)).into()))
            .get("MinorFont As ThemeFonts", |_, this| Ok(Object::new(ThemeFonts(this.0.clone(), false)).into()))
            .method("Load(FileName As String)", |call, this| {
                let theme = read_theme(call)?;
                change_theme(&this.0, |own| own.fonts = theme.fonts.clone())
            })
            .method("Save(FileName As String)", |call, this| {
                let element = this.0.context()?.theme.fonts.write();
                write_part(call, &element)
            });
    });
    library.class::<ThemeFonts>("ThemeFonts", |class| {
        common(class);
        class
            .function("Item(Index As MsoFontLanguageIndex) As ThemeFont", |call, this| {
                let script = call.long(0)?;
                let script = Some(script).filter(|script| (1..=3).contains(script)).ok_or_else(Fault::argument)?;
                Ok(Object::new(ThemeFont(this.0.clone(), this.1, script)).into())
            })
            .is_default()
            .get("Count As Long", |_, _| Ok(Value::Long(3)))
            .items(|_, this| {
                let font = |script: i32| Object::new(ThemeFont(this.0.clone(), this.1, script)).into();
                Ok(listed((1..=3).map(font).collect()))
            });
    });
    library.class::<ThemeFont>("ThemeFont", |class| {
        common(class);
        class.get("Name As String", |_, this| Ok(Value::text(this.read()?))).is_default().set(
            "Name(Value As String)",
            |call, this| {
                let (name, is_major, script) = (call.string(0)?, this.1, this.2);
                change_theme(&this.0, |theme| {
                    let fonts = if is_major { &mut theme.fonts.major } else { &mut theme.fonts.minor };
                    match script {
                        2 => fonts.complex_script = name,
                        3 => fonts.east_asian = name,
                        _ => fonts.latin = name,
                    }
                })
            },
        );
    });
    library.class::<OldColors>("ColorScheme", |class| {
        common(class);
        class
            .function("Colors(SchemeColor As PpColorSchemeIndex) As RGBColor", |call, this| {
                let index = call.long(0)?;
                old_slot(&this.0, index)?;
                Ok(Object::new(OldColor(this.0.clone(), index)).into())
            })
            .is_default()
            .get("Count As Long", |_, _| Ok(Value::Long(8)));
    });
    library.class::<OldColor>("RGBColor", |class| {
        common(class);
        class
            .get("RGB As MsoRGBType", |_, this| {
                let slot = old_slot(&this.0, this.1)?;
                Ok(Value::Long(number(this.0.context()?.theme.colors.color(slot))))
            })
            .is_default()
            .set("RGB(Value As MsoRGBType)", |call, this| set_slot(&this.0, old_slot(&this.0, this.1)?, call.long(0)?))
            .get("Type As MsoColorType", |_, _| Ok(Value::Long(1)));
    });
}

pub(crate) fn add(library: &mut Library) {
    add_designs(library);
    add_masters(library);
    add_themes(library);
}
