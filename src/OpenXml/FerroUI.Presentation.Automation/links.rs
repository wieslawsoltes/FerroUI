//! `ActionSettings` and `Hyperlinks`

use crate::place::SheetPlace;
use crate::powerpoint::{failed, out_of_range};
use crate::shapes::Shape;
use crate::text::TextRange;
use crate::transition::{SoundEffect, SoundOwner};
use crate::{common, count, host_object, keep, listed, slides, state, Member, PowerPoint};
use ferroui_drawingml::text::Hyperlink as Link;
use ferroui_presentation::edit::SoundChoice;
use ferroui_presentation::show::LinkAction;
use ferroui_presentation::transition::TransitionSound;
use ferroui_visualbasic_host::drawing::DrawnObject;
use ferroui_visualbasic_runtime::{Call, Fault, Library, Object, Outcome, Value};
use std::rc::Rc;

/// What a link is on.
#[derive(Clone)]
pub(crate) enum LinkOf {
    Shape(Shape),
    Text(TextRange),
}

/// A link with what starts it: a click, or the pointer over it.
#[derive(Clone)]
struct LinkPlace {
    of: LinkOf,
    is_hover: bool,
}

/// `ActionSettings`
struct ActionSettings(LinkOf);
host_object!(ActionSettings, "ActionSettings");
/// `ActionSetting`
struct ActionSetting(LinkPlace);
host_object!(ActionSetting, "ActionSetting");
/// `Hyperlink`
struct Hyperlink(LinkPlace);
host_object!(Hyperlink, "Hyperlink");
/// `Hyperlinks`
struct Hyperlinks(SheetPlace);
host_object!(Hyperlinks, "Hyperlinks");

impl LinkOf {
    fn shape(&self) -> &Shape {
        match self {
            Self::Shape(shape) => shape,
            Self::Text(text) => &text.shape,
        }
    }

    fn object(&self) -> Object {
        match self {
            Self::Shape(shape) => Object::new(shape.clone()),
            Self::Text(text) => Object::new(text.clone()),
        }
    }
}

impl Member for ActionSettings {
    fn app(&self) -> &PowerPoint {
        self.0.shape().app()
    }

    fn parent(&self) -> Object {
        self.0.object()
    }
}

impl Member for ActionSetting {
    fn app(&self) -> &PowerPoint {
        self.0.of.shape().app()
    }

    fn parent(&self) -> Object {
        actions(self.0.of.clone())
    }
}

impl Member for Hyperlink {
    fn app(&self) -> &PowerPoint {
        self.0.of.shape().app()
    }

    fn parent(&self) -> Object {
        Object::new(ActionSetting(self.0.clone()))
    }
}

impl Member for Hyperlinks {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        slides::sheet_object(&self.0)
    }
}

pub(crate) fn actions(of: LinkOf) -> Object {
    Object::new(ActionSettings(of))
}

pub(crate) fn all(place: &SheetPlace) -> Object {
    Object::new(Hyperlinks(place.clone()))
}

impl LinkPlace {
    fn link(&self) -> Outcome<Option<Link>> {
        Ok(match &self.of {
            LinkOf::Shape(shape) => {
                let shape = shape.get()?;
                if self.is_hover {
                    shape.hover.clone()
                } else {
                    shape.click.clone()
                }
            }
            LinkOf::Text(text) => {
                let (start, length) = text.extent()?;
                let links = TextRange::all(&text.shape).links()?;
                let is_in = |link: &&(usize, usize, Link)| link.0 < start + length.max(1) && start < link.0 + link.1;
                if self.is_hover {
                    None
                } else {
                    links.iter().find(is_in).map(|link| link.2.clone())
                }
            }
        })
    }

    fn action(&self) -> Outcome<LinkAction> {
        let Some(link) = self.link()? else { return Ok(LinkAction::None) };
        let place = &self.of.shape().place;
        let sheet = place.get()?;
        place.deck.read(|document| LinkAction::of(&link, &sheet, document))
    }

    fn tooltip(&self) -> Outcome<Option<String>> {
        Ok(self.link()?.and_then(|link| link.tooltip().map(str::to_owned)))
    }

    fn set(&self, action: Option<&LinkAction>, tooltip: Option<&str>) -> Outcome<()> {
        let is_hover = self.is_hover;
        let is_done = match &self.of {
            LinkOf::Shape(shape) => shape.edit(|editor| editor.set_link(action, tooltip, is_hover))?,
            LinkOf::Text(_) if is_hover => {
                return Err(failed("ActionSetting : Text reacts to clicks only."));
            }
            LinkOf::Text(text) => text.with_selected(|editor| editor.set_link(action, tooltip, false))?,
        };
        is_done.then_some(()).ok_or_else(|| failed("ActionSetting (unknown member) : Invalid request."))
    }

    /// The address, and the place behind it.
    fn address(&self) -> Outcome<(String, String)> {
        let place = &self.of.shape().place;
        Ok(match self.action()? {
            LinkAction::Open(target) => match target.split_once('#') {
                Some((address, place)) => (address.to_owned(), place.to_owned()),
                None => (target, String::new()),
            },
            LinkAction::Slide(index) => {
                let title = place.deck.read(|document| {
                    let (sheet, id) = (document.slide(index), document.slide_id(index)?);
                    Some(format!("{id},{},{}", index + 1, sheet.title().unwrap_or_else(|| slides::name_of(&sheet, id))))
                })?;
                (String::new(), title.unwrap_or_default())
            }
            _ => (String::new(), String::new()),
        })
    }

    fn set_address(&self, address: &str, behind: &str) -> Outcome<()> {
        let tooltip = self.tooltip()?;
        let action = if address.is_empty() && !behind.is_empty() {
            // The number of a slide, its place, and its title.
            let id = behind.split(',').next().and_then(|id| id.trim().parse::<u32>().ok());
            let index = self.of.shape().place.deck.read(|document| id.and_then(|id| document.index_of(id)))?;
            LinkAction::Slide(index.ok_or_else(|| failed("Hyperlink.SubAddress : The slide does not exist."))?)
        } else if behind.is_empty() {
            LinkAction::Open(address.to_owned())
        } else {
            LinkAction::Open(format!("{address}#{behind}"))
        };
        self.set(Some(&action), tooltip.as_deref())
    }
}

/// The number of `PpActionType`.
fn number_of(action: &LinkAction, has_link: bool) -> i32 {
    match action {
        LinkAction::None => 0,
        LinkAction::Next => 1,
        LinkAction::Previous => 2,
        LinkAction::First => 3,
        LinkAction::Last => 4,
        LinkAction::LastViewed => 5,
        LinkAction::End => 6,
        LinkAction::Slide(_) | LinkAction::Open(_) if has_link => 7,
        LinkAction::Slide(_) | LinkAction::Open(_) => 0,
        LinkAction::Macro(_) => 8,
        LinkAction::Program(_) => 9,
        LinkAction::CustomShow { .. } => 10,
        LinkAction::Media => 12,
    }
}

impl SoundOwner for ActionSetting {
    fn place(&self) -> &SheetPlace {
        &self.0.of.shape().place
    }

    fn parent(&self) -> Object {
        Object::new(ActionSetting(self.0.clone()))
    }

    fn sound(&self) -> Outcome<Option<TransitionSound>> {
        let Some(part) = self.0.link()?.and_then(|link| link.sound()) else { return Ok(None) };
        let uri = self.place().get()?.resolve(&part).unwrap_or_default();
        let name = uri.rsplit('/').next().unwrap_or_default().to_owned();
        Ok(Some(TransitionSound::Play { relationship: part.to_string(), name, is_looped: false }))
    }

    fn set_sound(&self, _sound: &SoundChoice) -> Outcome<()> {
        Err(failed("SoundEffect : The sound of an action cannot be changed."))
    }
}

fn add_actions(library: &mut Library) {
    library.class::<ActionSettings>("ActionSettings", |class| {
        common(class);
        class
            .function("Item(Index As PpMouseActivation) As ActionSetting", |call, this| {
                let is_hover = match call.long(0)? {
                    1 => false,
                    2 => true,
                    index => return Err(out_of_range("ActionSettings", index, 2)),
                };
                Ok(Object::new(ActionSetting(LinkPlace { of: this.0.clone(), is_hover })).into())
            })
            .is_default()
            .get("Count As Long", |_, _| Ok(Value::Long(2)))
            .items(|_, this| {
                let one = |is_hover| Object::new(ActionSetting(LinkPlace { of: this.0.clone(), is_hover })).into();
                Ok(listed(vec![one(false), one(true)]))
            });
    });
    library.class::<ActionSetting>("ActionSetting", |class| {
        common(class);
        class
            .get("Action As PpActionType", |_, this| {
                Ok(Value::Long(number_of(&this.0.action()?, this.0.link()?.is_some())))
            })
            .set("Action(Value As PpActionType)", |call, this| {
                let action = match call.long(0)? {
                    0 => return this.0.set(None, None),
                    1 => LinkAction::Next,
                    2 => LinkAction::Previous,
                    3 => LinkAction::First,
                    4 => LinkAction::Last,
                    5 => LinkAction::LastViewed,
                    6 => LinkAction::End,
                    // What these need is said by another property.
                    number @ (7..=10) => {
                        let old = this.0.action()?;
                        if number_of(&old, true) == number {
                            return Ok(());
                        }
                        match number {
                            7 => LinkAction::Slide(0),
                            8 => LinkAction::Macro(String::new()),
                            9 => LinkAction::Program(String::new()),
                            _ => LinkAction::CustomShow { id: 0, returns: false },
                        }
                    }
                    12 => LinkAction::Media,
                    _ => return Err(Fault::argument()),
                };
                this.0.set(Some(&action), this.0.tooltip()?.as_deref())
            })
            .get("Run As String", |_, this| match this.0.action()? {
                LinkAction::Macro(name) | LinkAction::Program(name) => Ok(Value::text(name)),
                _ => Ok(Value::text("")),
            })
            .set("Run(Value As String)", |call, this| {
                let name = call.string(0)?;
                let action = match this.0.action()? {
                    LinkAction::Program(_) => LinkAction::Program(name),
                    _ => LinkAction::Macro(name),
                };
                this.0.set(Some(&action), this.0.tooltip()?.as_deref())
            })
            .get("Hyperlink As Hyperlink", |_, this| Ok(Object::new(Hyperlink(this.0.clone())).into()))
            .get("SoundEffect As SoundEffect", |_, this| {
                Ok(Object::new(SoundEffect(Rc::new(ActionSetting(this.0.clone())))).into())
            })
            .get("SlideShowName As String", |_, this| {
                let LinkAction::CustomShow { id, .. } = this.0.action()? else { return Ok(Value::text("")) };
                let shows = this.0.of.shape().place.deck.read(|document| document.custom_shows())?;
                Ok(Value::text(shows.into_iter().find(|show| show.id == id).map(|show| show.name).unwrap_or_default()))
            })
            .set("SlideShowName(Value As String)", |call, this| {
                let name = call.string(0)?;
                if name.is_empty() && !matches!(this.0.action()?, LinkAction::CustomShow { .. }) {
                    return Ok(());
                }
                let shows = this.0.of.shape().place.deck.read(|document| document.custom_shows())?;
                let show = shows.into_iter().find(|show| show.name.eq_ignore_ascii_case(&name));
                let id = show.ok_or_else(|| crate::powerpoint::not_found("NamedSlideShows", &name))?.id;
                let returns = matches!(this.0.action()?, LinkAction::CustomShow { returns: true, .. });
                this.0.set(Some(&LinkAction::CustomShow { id, returns }), None)
            })
            .get("ShowAndReturn As MsoTriState", |_, this| {
                Ok(state(matches!(this.0.action()?, LinkAction::CustomShow { returns: true, .. })))
            })
            .set("ShowAndReturn(Value As MsoTriState)", |call, this| {
                let returns = call.flag(0)?;
                let LinkAction::CustomShow { id, .. } = this.0.action()? else { return Ok(()) };
                this.0.set(Some(&LinkAction::CustomShow { id, returns }), None)
            });
        keep(class, &[("AnimateAction", "MsoTriState", 0), ("ActionVerb", "String", 0)]);
    });
}

impl Hyperlinks {
    /// The links of the texts and of the shapes, in the order of the sheet.
    fn links(&self) -> Outcome<Vec<LinkPlace>> {
        let sheet = self.0.get()?;
        let mut shapes = Vec::new();
        for shape in &sheet.shapes {
            shape.visit(&mut |own| shapes.push((own.id, own.click.is_some(), own.text.is_some())));
        }
        let mut links = Vec::new();
        for (id, has_link, has_text) in shapes {
            let shape = Shape::new(&self.0, id);
            if has_text {
                for (start, length, _) in TextRange::all(&shape).links()? {
                    let text = TextRange::span(&shape, start, length);
                    links.push(LinkPlace { of: LinkOf::Text(text), is_hover: false });
                }
            }
            if has_link {
                links.push(LinkPlace { of: LinkOf::Shape(shape), is_hover: false });
            }
        }
        let mut found = Vec::new();
        for link in links {
            if number_of(&link.action()?, true) == 7 {
                found.push(link);
            }
        }
        Ok(found)
    }
}

fn add_addresses(class: &mut ferroui_visualbasic_runtime::ClassBuilder<'_, Hyperlink>) {
    /// The subject of a letter to an address.
    const SUBJECT: &str = "?subject=";
    class
        .get("Address As String", |_, this| Ok(Value::text(this.0.address()?.0)))
        .is_default()
        .set("Address(Value As String)", |call, this| {
            let address = call.string(0)?;
            if address.is_empty() && this.0.address()?.1.is_empty() {
                return this.0.set(None, None);
            }
            let behind = if address.is_empty() { this.0.address()?.1 } else { String::new() };
            this.0.set_address(&address, &behind)
        })
        .get("SubAddress As String", |_, this| Ok(Value::text(this.0.address()?.1)))
        .set("SubAddress(Value As String)", |call, this| {
            let behind = call.string(0)?;
            this.0.set_address(&this.0.address()?.0, &behind)
        })
        .get("EmailSubject As String", |_, this| {
            let address = this.0.address()?.0;
            Ok(Value::text(address.split_once(SUBJECT).map_or("", |parts| parts.1).replace("%20", " ")))
        })
        .set("EmailSubject(Value As String)", |call, this| {
            let (subject, (address, behind)) = (call.string(0)?, this.0.address()?);
            let address = address.split_once(SUBJECT).map_or(&*address, |parts| parts.0);
            this.0.set_address(&format!("{address}{SUBJECT}{}", subject.replace(' ', "%20")), &behind)
        });
}

fn add_links(library: &mut Library) {
    library.class::<Hyperlinks>("Hyperlinks", |class| {
        common(class);
        class
            .function("Item(Index As Long) As Hyperlink", |call, this| {
                let (index, links) = (call.long(0)?, this.links()?);
                let link = usize::try_from(index - 1).ok().and_then(|at| links.get(at).cloned());
                let link = link.ok_or_else(|| out_of_range("Hyperlinks", index, links.len()))?;
                Ok(Object::new(Hyperlink(link)).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(this.links()?.len())))
            .items(|_, this| {
                Ok(listed(this.links()?.into_iter().map(|link| Object::new(Hyperlink(link)).into()).collect()))
            });
    });
    library.class::<Hyperlink>("Hyperlink", |class| {
        common(class);
        add_addresses(class);
        class
            .get("Type As MsoHyperlinkType", |_, this| {
                Ok(Value::Long(if matches!(this.0.of, LinkOf::Text(_)) { 0 } else { 1 }))
            })
            .get("ScreenTip As String", |_, this| Ok(Value::text(this.0.tooltip()?.unwrap_or_default())))
            .set("ScreenTip(Value As String)", |call, this| {
                let (tooltip, action) = (call.string(0)?, this.0.action()?);
                this.0.set(Some(&action), Some(&tooltip))
            })
            .get("TextToDisplay As String", |_, this| match &this.0.of {
                LinkOf::Text(text) => Ok(Value::text(text.text()?)),
                LinkOf::Shape(shape) => Ok(Value::text(shape.text().map(|body| body.text()).unwrap_or_default())),
            })
            .set("TextToDisplay(Value As String)", |call, this| {
                let new = call.string(0)?;
                let LinkOf::Text(text) = &this.0.of else {
                    return Err(failed("Hyperlink.TextToDisplay : Invalid request.  The link is not on a text."));
                };
                let (action, tooltip) = (this.0.action()?, this.0.tooltip()?);
                let start = text.extent()?.0;
                text.set_text(&new)?;
                let text = TextRange::span(&text.shape, start, new.encode_utf16().count());
                LinkPlace { of: LinkOf::Text(text), is_hover: false }.set(Some(&action), tooltip.as_deref())
            })
            .method("Delete", |_, this| this.0.set(None, None))
            .method(
                "Follow([NewWindow As Boolean], [AddHistory As Boolean], [ExtraInfo As String], [Method As Long], \
                 [HeaderInfo As String])",
                |_, this| {
                    let (address, behind) = this.0.address()?;
                    let target = if behind.is_empty() { address } else { format!("{address}#{behind}") };
                    let deck = &this.0.of.shape().place.deck.deck;
                    deck.follow(&target).map_err(|error| failed(format_args!("Hyperlink.Follow : {error}")))
                },
            )
            .method("AddToFavorites", |_, _| Ok(()));
    });
}

/// The shape of an argument.
pub(crate) fn shape_argument(call: &mut Call<'_>, at: usize) -> Outcome<Shape> {
    call.object(at)?.downcast::<Shape>().cloned().ok_or_else(Fault::mismatch)
}

pub(crate) fn add(library: &mut Library) {
    add_actions(library);
    add_links(library);
}
