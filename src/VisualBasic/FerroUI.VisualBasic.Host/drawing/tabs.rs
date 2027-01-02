//! The ruler of a text with its tab stops: the classes of the library `Office`, and those with the
//! same members that PowerPoint has in its own library.

use super::text::TextRange2;
use super::{emu, points};
use ferroui_drawingml::text::{ParagraphProperties, TabAlignment, TabStop};
use ferroui_visualbasic_runtime::{Call, CallKind, ClassBuilder, Fault, HostObject, Items, Library, Object, Outcome, Value};
use std::cell::Cell;
use std::sync::Arc;

/// The names that a library gives to the classes of a ruler.
#[derive(Debug)]
pub struct RulerNames {
    pub library: &'static str,
    pub ruler: &'static str,
    pub levels: &'static str,
    pub level: &'static str,
    pub stops: &'static str,
    pub stop: &'static str,
    /// The levels that a ruler has.
    pub level_count: usize,
}

/// The ruler of the library `Office`.
pub static OFFICE_RULER: RulerNames = RulerNames {
    library: "Office",
    ruler: "Ruler2",
    levels: "RulerLevels2",
    level: "RulerLevel2",
    stops: "TabStops2",
    stop: "TabStop2",
    level_count: 9,
};

/// Where the lines of a text begin, and its tab stops.
#[derive(Clone)]
pub struct Ruler {
    names: &'static RulerNames,
    text: TextRange2,
    parent: Object,
}

struct Levels(Ruler);

/// A level, from 0.
struct Level(Ruler, usize);

struct Stops(Ruler);

/// A tab stop, by its position.
struct Stop(Ruler, Cell<i64>);

macro_rules! classes {
    ($($type:ident $name:ident |$this:ident| $ruler:expr;)*) => {
        $(
            impl HostObject for $type {
                fn class(&self) -> (&'static str, &'static str) {
                    let $this = self;
                    ($ruler.names.library, $ruler.names.$name)
                }
            }
        )*
    };
}

classes! {
    Ruler ruler |this| this;
    Levels levels |this| this.0;
    Level level |this| this.0;
    Stops stops |this| this.0;
    Stop stop |this| this.0;
}

/// `MsoTabStopType` and `PpTabStopType`, from 1.
const KINDS: [TabAlignment; 4] = [TabAlignment::Left, TabAlignment::Center, TabAlignment::Right, TabAlignment::Decimal];

fn kind_of(number: i32) -> Outcome<TabAlignment> {
    usize::try_from(number - 1).ok().and_then(|at| KINDS.get(at)).copied().ok_or_else(Fault::argument)
}

fn index(call: &mut Call<'_>, count: usize) -> Outcome<usize> {
    let index = usize::try_from(call.long(0)?).ok().and_then(|index| index.checked_sub(1));
    index.filter(|index| *index < count).ok_or_else(Fault::argument)
}

fn listed(objects: Vec<Value>) -> Items {
    let mut objects = objects.into_iter();
    Box::new(move |_| Ok(objects.next()))
}

impl Ruler {
    /// The ruler of the paragraphs of a range.
    pub fn of(text: TextRange2, parent: Object, names: &'static RulerNames) -> Self {
        Self { names, text, parent }
    }

    /// Its tab stops, the object `TabStops`.
    pub fn stops(self) -> Object {
        Object::new(Stops(self))
    }

    /// What a level says, or the paragraphs that have it.
    fn level(&self, level: usize) -> Outcome<ParagraphProperties> {
        let body = self.text.object().text()?;
        let own = body.paragraphs.iter().find(|paragraph| paragraph.properties.level() == level);
        let of_list = || body.list_style.level(level).map(|own| ParagraphProperties::clone(own));
        Ok(own.map(|own| ParagraphProperties::clone(&own.properties)).or_else(of_list).unwrap_or_default())
    }

    fn change_level(&self, level: usize, change: impl Fn(&mut ParagraphProperties)) -> Outcome<()> {
        self.text.object().change_text(&mut |body| {
            change(Arc::make_mut(&mut body.list_style).level_mut(level));
            for paragraph in body.paragraphs.iter_mut().filter(|paragraph| paragraph.properties.level() == level) {
                // What a paragraph says itself comes before its level.
                change(Arc::make_mut(&mut Arc::make_mut(paragraph).properties));
            }
        })
    }

    fn first<T>(&self, read: impl Fn(&ParagraphProperties) -> T) -> Outcome<T> {
        let body = self.text.object().text()?;
        let first = self.text.paragraphs_in(&body).next().and_then(|at| body.paragraphs.get(at));
        Ok(first.map_or_else(|| read(&ParagraphProperties::default()), |first| read(&first.properties)))
    }

    fn tabs(&self) -> Outcome<Vec<TabStop>> {
        self.first(|own| own.tabs.as_deref().map(<[_]>::to_vec).unwrap_or_default())
    }

    fn set_tabs(&self, mut tabs: Vec<TabStop>) -> Outcome<()> {
        tabs.sort_by_key(|tab| tab.position);
        let tabs: Arc<[TabStop]> = tabs.into();
        self.text.change_paragraphs(|own| own.tabs = Some(tabs.clone()))
    }
}

impl Stop {
    fn get(&self) -> Outcome<(Vec<TabStop>, usize)> {
        let tabs = self.0.tabs()?;
        let at = tabs.iter().position(|tab| tab.position == self.1.get());
        at.map(|at| (tabs, at)).ok_or_else(|| Fault::error(424))
    }
}

fn common<T: HostObject>(class: &mut ClassBuilder<'_, T>, ruler: fn(&T) -> &Ruler, parent: fn(&T) -> Object) {
    class.member(CallKind::Get, "Application As Object", move |call| {
        Ok(ruler(super::this::<T>(call.this.as_ref())?).text.object().application().into())
    });
    class.member(CallKind::Get, "Parent As Object", move |call| Ok(parent(super::this::<T>(call.this.as_ref())?).into()));
}

/// Adds the classes of a ruler to a library, with its own names for them.
pub fn add_ruler(library: &mut Library, names: &'static RulerNames) {
    let RulerNames { levels, level, stops, stop, .. } = names;
    library.class::<Ruler>(names.ruler, |class| {
        common(class, |this| this, |this| this.parent.clone());
        class.member(CallKind::Get, format!("Levels As {levels}"), |call| {
            Ok(Object::new(Levels(super::this::<Ruler>(call.this.as_ref())?.clone())).into())
        });
        class.member(CallKind::Get, format!("TabStops As {stops}"), |call| {
            Ok(super::this::<Ruler>(call.this.as_ref())?.clone().stops().into())
        });
    });
    library.class::<Levels>(names.levels, |class| {
        common(class, |this| &this.0, |this| Object::new(this.0.clone()));
        class.member(CallKind::Method, format!("Item(Index As Long) As {level}"), |call| {
            let ruler = super::this::<Levels>(call.this.as_ref())?.0.clone();
            let at = index(call, ruler.names.level_count)?;
            Ok(Object::new(Level(ruler, at)).into())
        });
        class.is_default();
        class.get("Count As Long", |_, this| Ok(Value::Long(this.0.names.level_count as i32)));
        class.items(|_, this| {
            let levels = 0..this.0.names.level_count;
            Ok(listed(levels.map(|at| Object::new(Level(this.0.clone(), at)).into()).collect()))
        });
    });
    library.class::<Level>(names.level, |class| {
        common(class, |this| &this.0, |this| Object::new(Levels(this.0.clone())));
        class
            .get("FirstMargin As Single", |_, this| {
                let own = this.0.level(this.1)?;
                Ok(points(own.margin_start.unwrap_or(0) + own.indent.unwrap_or(0)))
            })
            .set("FirstMargin(Value As Single)", |call, this| {
                let own = this.0.level(this.1)?;
                let indent = emu(call.number(0)?) - own.margin_start.unwrap_or(0);
                this.0.change_level(this.1, |own| own.indent = Some(indent))
            })
            .get("LeftMargin As Single", |_, this| Ok(points(this.0.level(this.1)?.margin_start.unwrap_or(0))))
            .set("LeftMargin(Value As Single)", |call, this| {
                let (own, margin) = (this.0.level(this.1)?, emu(call.number(0)?));
                // The first line stays where it is.
                let indent = own.margin_start.unwrap_or(0) + own.indent.unwrap_or(0) - margin;
                this.0.change_level(this.1, |own| (own.margin_start, own.indent) = (Some(margin), Some(indent)))
            });
    });
    library.class::<Stops>(names.stops, |class| {
        common(class, |this| &this.0, |this| Object::new(this.0.clone()));
        class.member(CallKind::Method, format!("Item(Index As Long) As {stop}"), |call| {
            let ruler = super::this::<Stops>(call.this.as_ref())?.0.clone();
            let tabs = ruler.tabs()?;
            let at = index(call, tabs.len())?;
            Ok(Object::new(Stop(ruler, tabs[at].position.into())).into())
        });
        class.is_default();
        class.member(CallKind::Method, format!("Add(Type As Long, Position As Single) As {stop}"), |call| {
            let tab = TabStop { alignment: kind_of(call.long(0)?)?, position: emu(call.number(1)?) };
            let ruler = super::this::<Stops>(call.this.as_ref())?.0.clone();
            let mut tabs = ruler.tabs()?;
            tabs.retain(|own| own.position != tab.position);
            tabs.push(tab);
            ruler.set_tabs(tabs)?;
            Ok(Object::new(Stop(ruler, tab.position.into())).into())
        });
        class
            .get("Count As Long", |_, this| Ok(Value::Long(this.0.tabs()?.len() as i32)))
            .items(|_, this| {
                let tabs = this.0.tabs()?.into_iter();
                Ok(listed(tabs.map(|tab| Object::new(Stop(this.0.clone(), tab.position.into())).into()).collect()))
            })
            .get("DefaultSpacing As Single", |_, this| Ok(points(this.0.first(|own| own.default_tab)?.unwrap_or(914_400))))
            .set("DefaultSpacing(Value As Single)", |call, this| {
                let space = emu(call.number(0)?);
                this.0.text.change_paragraphs(|own| own.default_tab = Some(space))
            });
    });
    library.class::<Stop>(names.stop, |class| {
        common(class, |this| &this.0, |this| this.0.clone().stops());
        class
            .get("Position As Single", |_, this| {
                let (tabs, at) = this.get()?;
                Ok(points(tabs[at].position))
            })
            .set("Position(Value As Single)", |call, this| {
                let ((mut tabs, at), position) = (this.get()?, emu(call.number(0)?));
                tabs[at].position = position;
                this.0.set_tabs(tabs)?;
                this.1.set(position);
                Ok(())
            })
            .get("Type As Long", |_, this| {
                let (tabs, at) = this.get()?;
                Ok(Value::Long(KINDS.iter().position(|known| *known == tabs[at].alignment).map_or(1, |at| at as i32 + 1)))
            })
            .set("Type(Value As Long)", |call, this| {
                let ((mut tabs, at), alignment) = (this.get()?, kind_of(call.long(0)?)?);
                tabs[at].alignment = alignment;
                this.0.set_tabs(tabs)
            })
            .method("Clear", |_, this| {
                let (mut tabs, at) = this.get()?;
                tabs.remove(at);
                this.0.set_tabs(tabs)
            });
    });
}
