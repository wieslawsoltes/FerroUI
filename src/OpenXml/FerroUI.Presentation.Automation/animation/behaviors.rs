//! `AnimationBehaviors`: what happens in an effect, one thing at a time.

use super::effect::{EffectObject, EffectPlace};
use crate::powerpoint::{failed, out_of_range};
use crate::{common, count, host_object, listed, this, Member, PowerPoint};
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::xml::ElementExt;
use ferroui_openxml::xml::{Element, Node};
use ferroui_openxml::Ns;
use ferroui_presentation::timing::{Behavior, BehaviorKind, ColorChange, Target, Value as Aim};
use ferroui_visualbasic_host::drawing::{ColorFormat, DrawnObject};
use ferroui_visualbasic_runtime::{CallKind, ClassBuilder, Fault, Library, Object, Outcome, Value};
use std::rc::Rc;

/// `AnimationBehaviors`
struct AnimationBehaviors(EffectPlace);
host_object!(AnimationBehaviors, "AnimationBehaviors");

pub(super) fn all(effect: &EffectPlace) -> Object {
    Object::new(AnimationBehaviors(effect.clone()))
}

/// One of them by its place.
#[derive(Clone)]
struct BehaviorPlace {
    effect: EffectPlace,
    at: usize,
}

/// `AnimationBehavior`
struct AnimationBehavior(BehaviorPlace);
host_object!(AnimationBehavior, "AnimationBehavior");

/// What a behavior of each kind is made of. The classes differ in their members only.
macro_rules! parts {
    ($($type:ident),*) => {
        $(
            struct $type(BehaviorPlace);
            host_object!($type, stringify!($type));

            impl Member for $type {
                fn app(&self) -> &PowerPoint {
                    self.0.effect.sheet.app()
                }

                fn parent(&self) -> Object {
                    Object::new(AnimationBehavior(self.0.clone()))
                }
            }
        )*
    };
}
parts!(MotionEffect, ColorEffect, ScaleEffect, RotationEffect, PropertyEffect, SetEffect, CommandEffect, FilterEffect);

impl Member for AnimationBehaviors {
    fn app(&self) -> &PowerPoint {
        self.0.sheet.app()
    }

    fn parent(&self) -> Object {
        EffectObject::object(self.0.clone())
    }
}

impl Member for AnimationBehavior {
    fn app(&self) -> &PowerPoint {
        self.0.effect.sheet.app()
    }

    fn parent(&self) -> Object {
        all(&self.0.effect)
    }
}

impl AnimationBehaviors {
    fn len(&self) -> Outcome<usize> {
        let effect = self.0.get()?;
        Ok(if effect.is_bare() { 0 } else { effect.behaviors.len() })
    }
}

impl BehaviorPlace {
    fn get(&self) -> Outcome<Behavior> {
        let effect = self.effect.get()?;
        effect.behaviors.get(self.at).cloned().ok_or_else(|| failed("AnimationBehavior : Object does not exist."))
    }

    fn change(&self, change: impl FnOnce(&mut Element)) -> Outcome<()> {
        let new = self.get()?.changed(change).ok_or_else(Fault::argument)?;
        self.set(new)
    }

    fn set(&self, new: Behavior) -> Outcome<()> {
        self.effect.change(|effect| {
            let mut all = effect.behaviors.to_vec();
            if let Some(own) = all.get_mut(self.at) {
                *own = new;
            }
            effect.behaviors = all.into();
        })
    }

    /// An attribute of it, as a number. A file has angles and parts in whole numbers.
    fn number(&self, name: &str, unit: f64) -> Outcome<f64> {
        let own = self.get()?;
        Ok(own.element().attr(name).and_then(|text| text.parse::<f64>().ok()).unwrap_or(0.0) / unit)
    }

    fn set_number(&self, name: &str, value: f64) -> Outcome<()> {
        self.change(|element| element.set_attr(Ns::NONE, name, (value.round() as i64).to_string()))
    }

    /// One of the numbers of a point of it, in parts of 100.
    fn point(&self, name: &str, axis: &str) -> Outcome<f64> {
        let own = self.get()?;
        let value = own.element().child_local(name).and_then(|point| point.percent(axis)).unwrap_or(0);
        Ok(f64::from(value) / 1_000.0)
    }

    fn set_point(&self, name: &str, axis: &str, value: f64) -> Outcome<()> {
        self.change(|element| {
            let value = ((value * 1_000.0).round() as i64).to_string();
            if element.child_local(name).is_none() {
                element.push(Element::new(Ns::P, name).with_attr("x", "0").with_attr("y", "0"));
            }
            for point in element.elements_mut().filter(|child| child.local == name) {
                point.set_attr(Ns::NONE, axis, value.clone());
            }
            sort(element);
        })
    }
}

/// Puts the children of a behavior into the order of the schema.
fn sort(element: &mut Element) {
    const ORDER: [&str; 7] = ["cBhvr", "by", "from", "to", "rCtr", "tavLst", "progress"];
    element.children.sort_by_key(|child| {
        element_of(child).and_then(|own| ORDER.iter().position(|known| own.local == *known)).unwrap_or(ORDER.len())
    });
}

/// The properties with their numbers of `MsoAnimProperty`.
const PROPERTIES: [(i32, &str); 36] = [
    (1, "ppt_x"),
    (2, "ppt_y"),
    (3, "ppt_w"),
    (4, "ppt_h"),
    (5, "style.opacity"),
    (6, "r"),
    (6, "ppt_r"),
    (6, "style.rotation"),
    (7, "ppt_c"),
    (8, "style.visibility"),
    (100, "style.fontWeight"),
    (101, "style.color"),
    (103, "style.fontStyle"),
    (104, "style.fontFamily"),
    (105, "style.textShadow"),
    (106, "style.fontSize"),
    (109, "style.textDecorationUnderline"),
    (110, "style.textDecorationLineThrough"),
    (1000, "imageData.gain"),
    (1001, "imageData.blacklevel"),
    (1002, "imageData.gamma"),
    (1003, "imageData.grayscale"),
    (1004, "fill.on"),
    (1005, "fillcolor"),
    (1005, "fill.color"),
    (1006, "fill.opacity"),
    (1007, "fill.color2"),
    (1008, "stroke.on"),
    (1009, "stroke.color"),
    (1010, "shadow.on"),
    (1011, "shadow.type"),
    (1012, "shadow.color"),
    (1013, "shadow.opacity"),
    (1014, "shadow.offset.x"),
    (1015, "shadow.offset.y"),
    (0, ""),
];

fn property_name(number: i32) -> Outcome<&'static str> {
    PROPERTIES.iter().find(|own| own.0 == number).map(|own| own.1).ok_or_else(Fault::argument)
}

fn property_number(name: &str) -> i32 {
    PROPERTIES.iter().find(|own| own.1 == name).map_or(0, |own| own.0)
}

fn property_of(own: &Behavior) -> i32 {
    match &own.kind {
        BehaviorKind::Set { property, .. } | BehaviorKind::Animate { property, .. } => property_number(property),
        _ => 0,
    }
}

fn set_property(place: &BehaviorPlace, number: i32) -> Outcome<()> {
    let name = property_name(number)?;
    place.change(|element| {
        for common in element.elements_mut().filter(|child| child.local == "cBhvr") {
            common.children.retain(|child| element_of(child).is_none_or(|own| own.local != "attrNameLst"));
            if !name.is_empty() {
                let name = Element::new(Ns::P, "attrName").with_text(name);
                common.push(Element::new(Ns::P, "attrNameLst").with_child(name));
            }
        }
    })
}

fn value_of(aim: &Aim) -> Value {
    match aim {
        Aim::Number(value) => Value::Double(*value),
        Aim::Text(text) => Value::text(text.as_str()),
        _ => Value::Empty,
    }
}

fn element_of(node: &Node) -> Option<&Element> {
    match node {
        Node::Element(element) => Some(element),
        Node::Text(_) => None,
    }
}

/// An element that holds a value of a macro.
fn aim_element(name: &str, value: &Value) -> Outcome<Element> {
    let (kind, text) = match value {
        Value::String(text) => ("strVal", text.to_str().to_string()),
        value => ("fltVal", value.to_f64()?.to_string()),
    };
    Ok(Element::new(Ns::P, name).with_child(Element::new(Ns::P, kind).with_attr("val", text)))
}

fn set_child(place: &BehaviorPlace, child: Element) -> Outcome<()> {
    place.change(|element| {
        element.children.retain(|own| element_of(own).is_none_or(|own| own.local != child.local));
        element.push(child);
        sort(element);
    })
}

/// The number of `MsoAnimType`.
fn kind_number(own: &Behavior) -> i32 {
    match &own.kind {
        BehaviorKind::Motion { .. } => 1,
        BehaviorKind::Color { .. } => 2,
        BehaviorKind::Scale { .. } => 3,
        BehaviorKind::Rotate { .. } => 4,
        BehaviorKind::Animate { .. } => 5,
        BehaviorKind::Command { .. } => 6,
        BehaviorKind::Filter { .. } => 7,
        BehaviorKind::Set { .. } => 8,
        BehaviorKind::Other => 0,
    }
}

/// A new behavior of a kind, which does nothing yet.
fn new_behavior(kind: i32, target: &Target, duration: f64) -> Outcome<Behavior> {
    let p = |name: &str| Element::new(Ns::P, name);
    let point = |name: &str, value: &str| p(name).with_attr("x", value).with_attr("y", value);
    let element = match kind {
        1 => p("animMotion")
            .with_attr("origin", "layout")
            .with_attr("path", "M 0 0 L 0.25 0 E")
            .with_attr("pathEditMode", "relative"),
        2 => {
            let color = DrawingColor::rgb(0xFF_0000).write();
            p("animClr").with_attr("clrSpc", "rgb").with_child(p("to").with_child(color))
        }
        3 => p("animScale").with_child(point("by", "150000")),
        4 => p("animRot").with_attr("by", "21600000"),
        5 => p("anim").with_attr("calcmode", "lin").with_attr("valueType", "num").with_child(p("tavLst")),
        6 => p("cmd").with_attr("type", "call").with_attr("cmd", "playFrom(0.0)"),
        7 => p("animEffect").with_attr("transition", "in").with_attr("filter", "fade"),
        8 => p("set").with_child(p("to").with_child(p("strVal").with_attr("val", "visible"))),
        _ => return Err(Fault::argument()),
    };
    let node = p("cTn").with_attr("dur", duration.round().to_string()).with_attr("fill", "hold");
    let names = match kind {
        1 => Some("ppt_x"),
        2 => Some("fillcolor"),
        4 => Some("r"),
        5 => Some("ppt_x"),
        8 => Some("style.visibility"),
        _ => None,
    };
    let mut common = p("cBhvr").with_child(node).with_child(p("tgtEl").with_child(p("sldTgt")));
    common.push_some(names.map(|name| p("attrNameLst").with_child(p("attrName").with_text(name))));
    let mut element = element;
    element.push(common);
    sort(&mut element);
    let own = Behavior::read(&element).ok_or_else(Fault::argument)?;
    Ok(own.with_target(target.clone()))
}

fn add_lists(library: &mut Library) {
    library.class::<AnimationBehaviors>("AnimationBehaviors", |class| {
        fn object(this: &AnimationBehaviors, at: usize) -> Value {
            Object::new(AnimationBehavior(BehaviorPlace { effect: this.0.clone(), at })).into()
        }
        common(class);
        class
            .function("Item(Index As Long) As AnimationBehavior", |call, this| {
                let (index, all) = (call.long(0)?, this.len()?);
                let at = usize::try_from(index - 1).ok().filter(|at| *at < all);
                Ok(object(this, at.ok_or_else(|| out_of_range("AnimationBehaviors", index, all))?))
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(this.len()?)))
            .items(|_, this| {
                let all = this.len()?;
                Ok(listed((0..all).map(|at| object(this, at)).collect()))
            })
            .function("Add(Type As MsoAnimType, [Index As Long = -1]) As AnimationBehavior", |call, this| {
                let (kind, index, effect) = (call.long(0)?, call.long_or(1, -1)?, this.0.get()?);
                let new = new_behavior(kind, &effect.target, effect.duration())?;
                let all = this.len()?;
                let at = usize::try_from(index - 1).unwrap_or(all).min(all);
                this.0.change(|effect| {
                    let mut all = if effect.is_bare() { Vec::new() } else { effect.behaviors.to_vec() };
                    all.insert(at, new);
                    effect.behaviors = all.into();
                })?;
                Ok(object(this, at))
            });
    });
    library.class::<AnimationBehavior>("AnimationBehavior", |class| {
        common(class);
        class
            .get("Type As MsoAnimType", |_, this| Ok(Value::Long(kind_number(&this.0.get()?))))
            .set("Type(Value As MsoAnimType)", |call, this| {
                let (kind, old) = (call.long(0)?, this.0.get()?);
                this.0.set(new_behavior(kind, &old.target, old.duration.unwrap_or(500.0))?)
            })
            .method("Delete", |_, this| {
                this.0.get()?;
                this.0.effect.change(|effect| {
                    let mut all = effect.behaviors.to_vec();
                    all.remove(this.0.at);
                    effect.behaviors = all.into();
                })
            })
            .method("MoveTo(toPos As Long)", |call, this| {
                let to = usize::try_from(call.long(0)? - 1).map_err(|_| Fault::argument())?;
                let all = this.0.effect.get()?.behaviors.len();
                if to >= all || this.0.at >= all {
                    return Err(Fault::argument());
                }
                this.0.effect.change(|effect| {
                    let mut all = effect.behaviors.to_vec();
                    let own = all.remove(this.0.at);
                    all.insert(to, own);
                    effect.behaviors = all.into();
                })
            })
            .get("Timing As Timing", |_, this| Ok(super::effect::timing(&this.0.effect).into()))
            .get("Accumulate As MsoAnimAccumulate", |_, this| {
                let is_always = this.0.get()?.element().child_local("cBhvr").and_then(|own| own.attr("accumulate"))
                    == Some("always");
                Ok(Value::Long(if is_always { 2 } else { 1 }))
            })
            .set("Accumulate(Value As MsoAnimAccumulate)", |call, this| {
                let value = if call.long(0)? == 2 { "always" } else { "none" };
                set_common(&this.0, "accumulate", value)
            })
            .get("Additive As MsoAnimAdditive", |_, this| {
                let is_sum =
                    this.0.get()?.element().child_local("cBhvr").and_then(|own| own.attr("additive")) == Some("sum");
                Ok(Value::Long(if is_sum { 2 } else { 1 }))
            })
            .set("Additive(Value As MsoAnimAdditive)", |call, this| {
                let value = if call.long(0)? == 2 { "sum" } else { "base" };
                set_common(&this.0, "additive", value)
            });
        add_parts(class);
    });
}

fn set_common(place: &BehaviorPlace, name: &str, value: &str) -> Outcome<()> {
    place.change(|element| {
        for common in element.elements_mut().filter(|child| child.local == "cBhvr") {
            common.set_attr(Ns::NONE, name, value.to_owned());
        }
    })
}

fn add_parts(class: &mut ClassBuilder<'_, AnimationBehavior>) {
    /// The object for a part, when the behavior is of this kind.
    fn part(this: &AnimationBehavior, kind: i32, object: fn(BehaviorPlace) -> Object) -> Outcome {
        if kind_number(&this.0.get()?) == kind {
            return Ok(object(this.0.clone()).into());
        }
        Err(failed("AnimationBehavior (unknown member) : Invalid request.  The behavior is of another type."))
    }
    class
        .get("MotionEffect As MotionEffect", |_, this| part(this, 1, |own| Object::new(MotionEffect(own))))
        .get("ColorEffect As ColorEffect", |_, this| part(this, 2, |own| Object::new(ColorEffect(own))))
        .get("ScaleEffect As ScaleEffect", |_, this| part(this, 3, |own| Object::new(ScaleEffect(own))))
        .get("RotationEffect As RotationEffect", |_, this| part(this, 4, |own| Object::new(RotationEffect(own))))
        .get("PropertyEffect As PropertyEffect", |_, this| part(this, 5, |own| Object::new(PropertyEffect(own))))
        .get("CommandEffect As CommandEffect", |_, this| part(this, 6, |own| Object::new(CommandEffect(own))))
        .get("FilterEffect As FilterEffect", |_, this| part(this, 7, |own| Object::new(FilterEffect(own))))
        .get("SetEffect As SetEffect", |_, this| part(this, 8, |own| Object::new(SetEffect(own))));
}

/// The numbers `ByX`, `ByY`, `FromX` and so on of a motion or a size.
fn add_points<T: Member>(class: &mut ClassBuilder<'_, T>, place: fn(&T) -> &BehaviorPlace) {
    for (name, point) in [("By", "by"), ("From", "from"), ("To", "to")] {
        for (axis, key) in [("X", "x"), ("Y", "y")] {
            class.member(CallKind::Get, format!("{name}{axis} As Single"), move |call| {
                Ok(Value::Single(place(this::<T>(call)?).point(point, key)? as f32))
            });
            class.member(CallKind::Let, format!("{name}{axis}(Value As Single)"), move |call| {
                let value = call.number(0)?;
                place(this::<T>(call)?).set_point(point, key, value).map(|()| Value::Empty)
            });
        }
    }
}

fn add_movement(library: &mut Library) {
    library.class::<MotionEffect>("MotionEffect", |class| {
        common(class);
        add_points(class, |this| &this.0);
        class
            .get("Path As String", |_, this| match this.0.get()?.kind {
                BehaviorKind::Motion { path } => Ok(Value::text(path.as_str())),
                _ => Ok(Value::text("")),
            })
            .set("Path(Value As String)", |call, this| {
                let path = call.string(0)?;
                this.0.change(|element| element.set_attr(Ns::NONE, "path", path))
            });
    });
    library.class::<ScaleEffect>("ScaleEffect", |class| {
        common(class);
        add_points(class, |this| &this.0);
    });
    library.class::<RotationEffect>("RotationEffect", |class| {
        common(class);
        for (name, key) in [("By", "by"), ("From", "from"), ("To", "to")] {
            class.member(CallKind::Get, format!("{name} As Single"), move |call| {
                Ok(Value::Single(this::<RotationEffect>(call)?.0.number(key, 60_000.0)? as f32))
            });
            class.member(CallKind::Let, format!("{name}(Value As Single)"), move |call| {
                let value = call.number(0)?;
                this::<RotationEffect>(call)?.0.set_number(key, value * 60_000.0).map(|()| Value::Empty)
            });
        }
    });
    library.class::<ColorEffect>("ColorEffect", |class| {
        common(class);
        for (name, key) in [("By", "by"), ("From", "from"), ("To", "to")] {
            class.member(CallKind::Get, format!("{name} As ColorFormat"), move |call| {
                let place = this::<ColorEffect>(call)?.0.clone();
                let (read, write) = (place.clone(), place.clone());
                let owner: Rc<dyn DrawnObject> = Rc::new(place.effect.shape()?);
                let color = ColorFormat::new(
                    &owner,
                    move |_| {
                        Ok(match read.get()?.kind {
                            BehaviorKind::Color { from, .. } if key == "from" => from,
                            BehaviorKind::Color { change: ColorChange::To(color), .. } if key == "to" => Some(color),
                            _ => None,
                        })
                    },
                    move |_, color: DrawingColor| set_child(&write, Element::new(Ns::P, key).with_child(color.write())),
                );
                Ok(Object::new(color).into())
            });
        }
    });
}

fn add_values(library: &mut Library) {
    library.class::<SetEffect>("SetEffect", |class| {
        common(class);
        class
            .get("Property As MsoAnimProperty", |_, this| Ok(Value::Long(property_of(&this.0.get()?))))
            .set("Property(Value As MsoAnimProperty)", |call, this| set_property(&this.0, call.long(0)?))
            .get("To As Variant", |_, this| match this.0.get()?.kind {
                BehaviorKind::Set { value, .. } => Ok(value_of(&value)),
                _ => Ok(Value::Empty),
            })
            .set("To(Value As Variant)", |call, this| {
                let value = call.plain(0)?;
                set_child(&this.0, aim_element("to", &value)?)
            });
    });
    library.class::<CommandEffect>("CommandEffect", |class| {
        common(class);
        class
            .get("Command As String", |_, this| match this.0.get()?.kind {
                BehaviorKind::Command { command } => Ok(Value::text(command.as_str())),
                _ => Ok(Value::text("")),
            })
            .set("Command(Value As String)", |call, this| {
                let command = call.string(0)?;
                this.0.change(|element| element.set_attr(Ns::NONE, "cmd", command))
            })
            .get("Type As MsoAnimCommandType", |_, this| {
                Ok(Value::Long(match this.0.get()?.element().attr("type") {
                    Some("evt") => 0,
                    Some("verb") => 2,
                    _ => 1,
                }))
            })
            .set("Type(Value As MsoAnimCommandType)", |call, this| {
                let kind = ["evt", "call", "verb"].get(call.long(0)? as usize).copied().ok_or_else(Fault::argument)?;
                this.0.change(|element| element.set_attr(Ns::NONE, "type", kind.to_owned()))
            })
            .get("Bookmark As String", |_, _| Ok(Value::text("")));
    });
}

/// The filters with their numbers of `MsoAnimFilterEffectType`.
const FILTERS: [(i32, &str); 17] = [
    (1, "barn"),
    (2, "blinds"),
    (3, "box"),
    (4, "checkerboard"),
    (5, "circle"),
    (6, "diamond"),
    (7, "dissolve"),
    (8, "fade"),
    (9, "image"),
    (10, "pixelate"),
    (11, "plus"),
    (12, "randombar"),
    (13, "slide"),
    (14, "stretch"),
    (15, "strips"),
    (16, "wedge"),
    (17, "wheel"),
];

/// Their variants with the numbers of `MsoAnimFilterEffectSubtype`.
const VARIANTS: [(i32, &str); 25] = [
    (1, "inVertical"),
    (2, "outVertical"),
    (3, "inHorizontal"),
    (4, "outHorizontal"),
    (5, "horizontal"),
    (6, "vertical"),
    (7, "in"),
    (8, "out"),
    (9, "across"),
    (10, "fromLeft"),
    (11, "fromRight"),
    (12, "fromTop"),
    (13, "fromBottom"),
    (14, "downLeft"),
    (15, "upLeft"),
    (16, "downRight"),
    (17, "upRight"),
    (18, "1"),
    (19, "2"),
    (20, "3"),
    (21, "4"),
    (22, "8"),
    (23, "left"),
    (24, "right"),
    (25, "down"),
];

fn add_filters(library: &mut Library) {
    /// The name of the filter and the one of its variant.
    fn names(this: &FilterEffect) -> Outcome<(String, String)> {
        let own = this.0.get()?;
        let text = own.element().attr("filter").unwrap_or_default();
        let (name, variant) = text.split_once('(').unwrap_or((text, ""));
        Ok((name.to_owned(), variant.trim_end_matches(')').to_owned()))
    }
    fn set(this: &FilterEffect, name: &str, variant: &str) -> Outcome<()> {
        let text = if variant.is_empty() { name.to_owned() } else { format!("{name}({variant})") };
        this.0.change(|element| element.set_attr(Ns::NONE, "filter", text))
    }
    library.class::<FilterEffect>("FilterEffect", |class| {
        common(class);
        class
            .get("Type As MsoAnimFilterEffectType", |_, this| {
                let name = names(this)?.0;
                Ok(Value::Long(FILTERS.iter().find(|own| own.1 == name).map_or(0, |own| own.0)))
            })
            .set("Type(Value As MsoAnimFilterEffectType)", |call, this| {
                let number = call.long(0)?;
                let name = FILTERS.iter().find(|own| own.0 == number).ok_or_else(Fault::argument)?.1;
                set(this, name, &names(this)?.1)
            })
            .get("Subtype As MsoAnimFilterEffectSubtype", |_, this| {
                let name = names(this)?.1;
                Ok(Value::Long(VARIANTS.iter().find(|own| own.1 == name).map_or(0, |own| own.0)))
            })
            .set("Subtype(Value As MsoAnimFilterEffectSubtype)", |call, this| {
                let number = call.long(0)?;
                let variant = match number {
                    0 => "",
                    26 => "up",
                    number => VARIANTS.iter().find(|own| own.0 == number).ok_or_else(Fault::argument)?.1,
                };
                set(this, &names(this)?.0, variant)
            })
            .get("Reveal As MsoTriState", |_, this| {
                Ok(crate::state(!matches!(this.0.get()?.kind, BehaviorKind::Filter { hides: true, .. })))
            })
            .set("Reveal(Value As MsoTriState)", |call, this| {
                let way = if call.flag(0)? { "in" } else { "out" };
                this.0.change(|element| element.set_attr(Ns::NONE, "transition", way.to_owned()))
            });
    });
}

/// `AnimationPoints`: the values that a property goes through.
struct AnimationPoints(BehaviorPlace);
host_object!(AnimationPoints, "AnimationPoints");

/// `AnimationPoint`
struct AnimationPoint(BehaviorPlace, usize);
host_object!(AnimationPoint, "AnimationPoint");

impl Member for AnimationPoints {
    fn app(&self) -> &PowerPoint {
        self.0.effect.sheet.app()
    }

    fn parent(&self) -> Object {
        Object::new(PropertyEffect(self.0.clone()))
    }
}

impl Member for AnimationPoint {
    fn app(&self) -> &PowerPoint {
        self.0.effect.sheet.app()
    }

    fn parent(&self) -> Object {
        Object::new(AnimationPoints(self.0.clone()))
    }
}

/// The elements with the values that a property goes through.
fn frames(own: &Behavior) -> Vec<Element> {
    own.element().child_local("tavLst").map(|list| list.elements().cloned().collect()).unwrap_or_default()
}

fn set_frames(place: &BehaviorPlace, frames: Vec<Element>) -> Outcome<()> {
    set_child(place, Element::new(Ns::P, "tavLst").with_children(frames))
}

impl AnimationPoint {
    fn get(&self) -> Outcome<Element> {
        frames(&self.0.get()?).get(self.1).cloned().ok_or_else(|| failed("AnimationPoint : Object does not exist."))
    }

    fn change(&self, change: impl FnOnce(&mut Element)) -> Outcome<()> {
        let mut all = frames(&self.0.get()?);
        change(all.get_mut(self.1).ok_or_else(|| Fault::error(5))?);
        set_frames(&self.0, all)
    }
}

fn add_properties(library: &mut Library) {
    library.class::<PropertyEffect>("PropertyEffect", |class| {
        common(class);
        class
            .get("Property As MsoAnimProperty", |_, this| Ok(Value::Long(property_of(&this.0.get()?))))
            .set("Property(Value As MsoAnimProperty)", |call, this| set_property(&this.0, call.long(0)?))
            .get("Points As AnimationPoints", |_, this| Ok(Object::new(AnimationPoints(this.0.clone())).into()));
        for (name, key) in [("From", "from"), ("To", "to")] {
            class.member(CallKind::Get, format!("{name} As Variant"), move |call| {
                let own = this::<PropertyEffect>(call)?.0.get()?;
                Ok(own
                    .element()
                    .attr(key)
                    .map_or(Value::Empty, |text| text.parse().map_or_else(|_| Value::text(text), Value::Double)))
            });
            class.member(CallKind::Let, format!("{name}(Value As Variant)"), move |call| {
                let value = call.string(0)?;
                this::<PropertyEffect>(call)?.0.change(|element| element.set_attr(Ns::NONE, key, value))?;
                Ok(Value::Empty)
            });
        }
    });
    library.class::<AnimationPoints>("AnimationPoints", |class| {
        fn object(this: &AnimationPoints, at: usize) -> Value {
            Object::new(AnimationPoint(this.0.clone(), at)).into()
        }
        common(class);
        class
            .function("Item(Index As Long) As AnimationPoint", |call, this| {
                let (index, all) = (call.long(0)?, frames(&this.0.get()?).len());
                let at = usize::try_from(index - 1).ok().filter(|at| *at < all);
                Ok(object(this, at.ok_or_else(|| out_of_range("AnimationPoints", index, all))?))
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(frames(&this.0.get()?).len())))
            .items(|_, this| {
                let all = frames(&this.0.get()?).len();
                Ok(listed((0..all).map(|at| object(this, at)).collect()))
            })
            .function("Add([Index As Long = -1]) As AnimationPoint", |call, this| {
                let (index, mut all) = (call.long_or(0, -1)?, frames(&this.0.get()?));
                let at = usize::try_from(index - 1).unwrap_or(all.len()).min(all.len());
                let value = aim_element("val", &Value::Double(0.0))?;
                let time = if at == 0 { "0" } else { "100000" };
                all.insert(at, Element::new(Ns::P, "tav").with_attr("tm", time).with_child(value));
                set_frames(&this.0, all)?;
                Ok(object(this, at))
            })
            .get("Smooth As MsoTriState", |_, this| {
                Ok(crate::state(this.0.get()?.element().attr("calcmode") != Some("discrete")))
            })
            .set("Smooth(Value As MsoTriState)", |call, this| {
                let mode = if call.flag(0)? { "lin" } else { "discrete" };
                this.0.change(|element| element.set_attr(Ns::NONE, "calcmode", mode.to_owned()))
            });
    });
    library.class::<AnimationPoint>("AnimationPoint", |class| {
        common(class);
        class
            .get("Time As Single", |_, this| {
                Ok(Value::Single((f64::from(this.get()?.percent("tm").unwrap_or(0)) / 100_000.0) as f32))
            })
            .set("Time(Value As Single)", |call, this| {
                let time = call.number(0)?;
                if !(0.0..=1.0).contains(&time) {
                    return Err(Fault::argument());
                }
                let time = ((time * 100_000.0).round() as i64).to_string();
                this.change(|element| element.set_attr(Ns::NONE, "tm", time))
            })
            .get("Value As Variant", |_, this| {
                let own = this.get()?;
                let value = own.child_local("val").and_then(|own| own.elements().next());
                let text = value.and_then(|value| value.attr("val")).unwrap_or_default().to_owned();
                Ok(text.parse().map_or_else(|_| Value::text(&text), Value::Double))
            })
            .set("Value(Value As Variant)", |call, this| {
                let value = aim_element("val", &call.plain(0)?)?;
                this.change(|element| {
                    element.children.retain(|own| element_of(own).is_none_or(|own| own.local != "val"));
                    element.push(value);
                })
            })
            .get("Formula As String", |_, this| Ok(Value::text(this.get()?.attr("fmla").unwrap_or_default())))
            .set("Formula(Value As String)", |call, this| {
                let formula = call.string(0)?;
                this.change(|element| element.set_attr(Ns::NONE, "fmla", formula))
            })
            .method("Delete", |_, this| {
                let mut all = frames(&this.0.get()?);
                if this.1 < all.len() {
                    all.remove(this.1);
                }
                set_frames(&this.0, all)
            });
    });
}

pub(super) fn add(library: &mut Library) {
    add_lists(library);
    add_movement(library);
    add_values(library);
    add_filters(library);
    add_properties(library);
}
