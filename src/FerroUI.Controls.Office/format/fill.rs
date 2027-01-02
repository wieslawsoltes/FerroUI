//! The rows for a fill: of shapes, of a text, and of the background.

use super::form::{button, Form, Number};
use super::gradient_bar::{GradientBar, StopChange};
use super::{solid, words, FormatSession};
use crate::{PaletteColor, Tile, TileGallery};
use ferroui_base::media::Color;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::Rect;
use ferroui_drawingml::color::{DrawingColor, Rgba, SchemeColor, SchemeSlot, TransformKind};
use ferroui_drawingml::fill::{
    Fill, GradientFill, GradientKind, GradientPath, GradientStop, PatternFill, PatternKind, RelativeInsets,
};
use ferroui_drawingml::xml::Named;
use std::cell::Cell;
use std::rc::Rc;

/// A fill with the color that it has from a style.
pub type SeenFill = (Fill, Option<Rgba>);

type GetFill<E> = Rc<dyn Fn(&E) -> Option<SeenFill>>;
type SetFill<E> = Rc<dyn Fn(&mut E, Fill)>;

/// A fill that is there without being written, as a part of a chart has one.
pub struct AutomaticFill<E> {
    /// Whether what is selected can have one. Then it has it while no other is read.
    pub is_there: Rc<dyn Fn(&E) -> bool>,
    /// Takes the written fill away.
    pub clear: Rc<dyn Fn(&mut E)>,
}

impl<E> Clone for AutomaticFill<E> {
    fn clone(&self) -> Self {
        Self { is_there: Rc::clone(&self.is_there), clear: Rc::clone(&self.clear) }
    }
}

/// Where a fill is read and written in an editor.
pub struct FillPlace<E> {
    pub get: GetFill<E>,
    pub set: SetFill<E>,
    /// Asks for the file of a picture, where a fill can be one.
    pub pick_picture: Option<Rc<dyn Fn()>>,
    pub automatic: Option<AutomaticFill<E>>,
}

impl<E> FillPlace<E> {
    pub fn new(get: impl Fn(&E) -> Option<SeenFill> + 'static, set: impl Fn(&mut E, Fill) + 'static) -> Self {
        Self { get: Rc::new(get), set: Rc::new(set), pick_picture: None, automatic: None }
    }

    /// The same for a fill that can be a picture from a file.
    pub fn with_pictures(self, pick: Option<Rc<dyn Fn()>>) -> Self {
        Self { pick_picture: pick, ..self }
    }

    /// The same for a fill that can be automatic.
    pub fn with_automatic(self, is_there: impl Fn(&E) -> bool + 'static, clear: impl Fn(&mut E) + 'static) -> Self {
        Self { automatic: Some(AutomaticFill { is_there: Rc::new(is_there), clear: Rc::new(clear) }), ..self }
    }
}

impl<E> Clone for FillPlace<E> {
    fn clone(&self) -> Self {
        Self {
            get: Rc::clone(&self.get),
            set: Rc::clone(&self.set),
            pick_picture: self.pick_picture.clone(),
            automatic: self.automatic.clone(),
        }
    }
}

/// The color that something without one gets.
pub const ACCENT: PaletteColor = PaletteColor::Theme(SchemeColor::Slot(SchemeSlot::Accent1), 0);

/// A color for a palette. One that is not in the palette is there by its value.
pub fn palette_color<S: FormatSession>(editor: &S::Editor, color: &DrawingColor, style: Option<Rgba>) -> PaletteColor {
    PaletteColor::from_drawing(color).unwrap_or_else(|| PaletteColor::of_color(S::resolve(editor, color, style)))
}

/// The opacity in percent.
pub fn opacity(color: &DrawingColor) -> f64 {
    let alpha = color.transforms.iter().rev().find(|change| change.kind == TransformKind::Alpha);
    alpha.map_or(100.0, |alpha| f64::from(alpha.value) / 1_000.0)
}

/// A color with another opacity, in percent.
pub fn with_opacity(mut color: DrawingColor, percent: f64) -> DrawingColor {
    color.transforms.retain(|change| change.kind != TransformKind::Alpha);
    if percent < 100.0 {
        color = color.with(TransformKind::Alpha, (percent.max(0.0) * 1_000.0).round() as i32);
    }
    color
}

/// The color of a palette with the opacity of the one before.
pub fn recolored(new: PaletteColor, old: Option<&DrawingColor>) -> Option<DrawingColor> {
    let color = new.to_drawing()?;
    Some(with_opacity(color, old.map_or(100.0, opacity)))
}

/// The first color of a fill, for another kind of fill.
fn first_color(fill: &Fill, style: Option<Rgba>) -> DrawingColor {
    let color = match fill {
        Fill::Solid(color) => Some(color),
        Fill::Gradient(gradient) => gradient.stops.first().map(|stop| &stop.color),
        Fill::Pattern(pattern) => Some(&pattern.foreground),
        _ => None,
    };
    let is_placeholder = |color: &&DrawingColor| {
        matches!(color.base, ferroui_drawingml::color::ColorBase::Scheme(SchemeColor::Placeholder))
    };
    match (color.filter(|color| !is_placeholder(color)), style) {
        (Some(color), _) => color.clone(),
        (None, Some(style)) => DrawingColor::rgb(style.to_color().to_uint32() & 0xFF_FFFF),
        (None, None) => ACCENT.to_drawing().unwrap_or_else(|| DrawingColor::rgb(0)),
    }
}

fn kind_of(fill: &Fill) -> usize {
    match fill {
        Fill::None => 0,
        Fill::Solid(_) => 1,
        Fill::Gradient(_) => 2,
        Fill::Pattern(_) => 3,
        Fill::Picture(_) => 4,
        Fill::Group => 5,
    }
}

const KINDS: [&str; 6] = ["No fill", "Solid fill", "Gradient fill", "Pattern fill", "Picture fill", "Group fill"];

/// The middle of the shape for the gradients that go to a point.
const MIDDLE: RelativeInsets = RelativeInsets { left: 50_000, top: 50_000, right: 50_000, bottom: 50_000 };

/// Where the gradients that go to a point can start.
const DIRECTIONS: [&str; 5] =
    ["From the center", "From the top left", "From the top right", "From the bottom left", "From the bottom right"];

/// The point of a direction, and the tile that has its center there.
fn direction(index: usize) -> (RelativeInsets, RelativeInsets) {
    const WHOLE: i32 = 100_000;
    if index == 0 {
        return (MIDDLE, RelativeInsets::ZERO);
    }
    let (is_right, is_bottom) = ((index - 1) % 2 == 1, index > 2);
    let part = |is_there: bool, value: i32| if is_there { value } else { 0 };
    let insets = |value: i32, is_right: bool, is_bottom: bool| RelativeInsets {
        left: part(is_right, value),
        top: part(is_bottom, value),
        right: part(!is_right, value),
        bottom: part(!is_bottom, value),
    };
    (insets(WHOLE, is_right, is_bottom), insets(-WHOLE, !is_right, !is_bottom))
}

fn gradient(fill: Option<SeenFill>) -> Option<GradientFill> {
    match fill?.0 {
        Fill::Gradient(gradient) => Some(*gradient),
        _ => None,
    }
}

fn pattern(fill: Option<SeenFill>) -> Option<PatternFill> {
    match fill?.0 {
        Fill::Pattern(pattern) => Some(*pattern),
        _ => None,
    }
}

/// The rows for a fill, of the first `kinds` of the kinds of fills.
pub fn add_fill<S: FormatSession>(form: &Form<S>, place: &FillPlace<S::Editor>, kinds: usize) {
    let FillPlace { get, set, pick_picture, automatic } = place.clone();
    let is = |kind: usize| {
        let get = Rc::clone(&get);
        move |editor: &S::Editor| get(editor).is_some_and(|(fill, _)| kind_of(&fill) == kind)
    };
    let (read, write) = (Rc::clone(&get), Rc::clone(&set));
    let can_be = automatic.clone();
    let shown = move |editor: &S::Editor| {
        let mut names: Vec<String> = KINDS[..kinds].iter().map(|name| (*name).to_owned()).collect();
        let mut selected = read(editor).map(|(fill, _)| kind_of(&fill));
        // It is the last choice.
        if can_be.as_ref().is_some_and(|automatic| (automatic.is_there)(editor)) {
            selected.get_or_insert(names.len());
            names.push("Automatic".to_owned());
        }
        (names, selected)
    };
    form.choice_of("Fill", shown, {
        let (read, pick, own) = (Rc::clone(&get), pick_picture.clone(), form.clone());
        move |editor, kind| {
            if kind == kinds {
                automatic.iter().for_each(|automatic| (automatic.clear)(editor));
                return;
            }
            let known = read(editor);
            if known.as_ref().is_some_and(|(old, _)| kind_of(old) == kind) {
                return;
            }
            let (old, style) = known.unwrap_or((Fill::None, None));
            let color = first_color(&old, style);
            let fill = match kind {
                0 => Fill::None,
                1 => Fill::Solid(color),
                2 => {
                    let light = color
                        .clone()
                        .with(TransformKind::LuminanceModulation, 40_000)
                        .with(TransformKind::LuminanceOffset, 60_000);
                    Fill::Gradient(Box::new(GradientFill::linear(90.0, [light, color])))
                }
                3 => Fill::Pattern(Box::new(PatternFill {
                    kind: PatternKind::WideUpwardDiagonal,
                    foreground: color,
                    background: DrawingColor::scheme(SchemeColor::Background1),
                })),
                5 => Fill::Group,
                // A picture comes from a file. Until there is one, the fill is what it was.
                _ => {
                    let (pick, own) = (pick.clone(), own.clone());
                    let ask = move || {
                        own.update();
                        pick.iter().for_each(|pick| pick());
                    };
                    Dispatcher::ui_thread().post_local(ask, DispatcherPriority::INPUT);
                    return;
                }
            };
            write(editor, fill);
        }
    });

    let solid = form.group(is(1));
    add_solid(&solid, place, "Color");

    let part = form.group(is(2));
    let change = {
        let (get, set) = (Rc::clone(&get), Rc::clone(&set));
        Rc::new(move |editor: &mut S::Editor, change: &dyn Fn(&mut GradientFill)| {
            if let Some(mut gradient) = gradient(get(editor)) {
                change(&mut gradient);
                set(editor, Fill::Gradient(Box::new(gradient)));
            }
        })
    };
    let (read, write) = (Rc::clone(&get), Rc::clone(&change));
    part.choice(
        "Type",
        &["Linear", "Radial", "Rectangular", "Path"],
        move |editor| {
            Some(match gradient(read(editor))?.kind {
                GradientKind::Linear { .. } => 0,
                GradientKind::Path { path: GradientPath::Circle, .. } => 1,
                GradientKind::Path { path: GradientPath::Rectangle, .. } => 2,
                GradientKind::Path { .. } => 3,
            })
        },
        move |editor, kind| {
            write(editor, &|gradient| {
                let fill_to = match gradient.kind {
                    GradientKind::Path { fill_to, .. } if kind != 3 => fill_to,
                    _ => {
                        gradient.tile = RelativeInsets::ZERO;
                        MIDDLE
                    }
                };
                let path = |path| GradientKind::Path { path, fill_to };
                gradient.kind = match kind {
                    0 => GradientKind::Linear { angle: 5_400_000, is_scaled: false },
                    1 => path(GradientPath::Circle),
                    2 => path(GradientPath::Rectangle),
                    _ => path(GradientPath::Shape),
                };
            });
        },
    );
    let (read, write) = (Rc::clone(&get), Rc::clone(&change));
    let angle = part.group({
        let read = Rc::clone(&get);
        move |editor| matches!(gradient(read(editor)), Some(GradientFill { kind: GradientKind::Linear { .. }, .. }))
    });
    angle.number(
        "Angle",
        Number::DEGREES.from(0.0, 359.9),
        move |editor| match gradient(read(editor))?.kind {
            GradientKind::Linear { angle, .. } => Some(f64::from(angle) / 60_000.0),
            GradientKind::Path { .. } => None,
        },
        move |editor, degrees| {
            write(editor, &|gradient| {
                if let GradientKind::Linear { angle, .. } = &mut gradient.kind {
                    *angle = (degrees * 60_000.0).round() as i32;
                }
            });
        },
    );
    let (read, write) = (Rc::clone(&get), Rc::clone(&change));
    let directions = part.group({
        let read = Rc::clone(&get);
        move |editor| {
            gradient(read(editor)).is_some_and(|gradient| {
                matches!(gradient.kind, GradientKind::Path { path: GradientPath::Circle | GradientPath::Rectangle, .. })
            })
        }
    });
    directions.choice(
        "Direction",
        &DIRECTIONS,
        move |editor| match gradient(read(editor))?.kind {
            GradientKind::Path { fill_to, .. } => (0..DIRECTIONS.len()).find(|index| direction(*index).0 == fill_to),
            GradientKind::Linear { .. } => None,
        },
        move |editor, index| {
            write(editor, &|gradient| {
                if let GradientKind::Path { fill_to, .. } = &mut gradient.kind {
                    (*fill_to, gradient.tile) = direction(index);
                }
            });
        },
    );
    add_stops(&part, &get, &change);
    let (read, write) = (Rc::clone(&get), Rc::clone(&change));
    part.check(
        "Rotate with shape",
        move |editor| Some(gradient(read(editor))?.rotates_with_shape != Some(false)),
        move |editor, value| write(editor, &|gradient| gradient.rotates_with_shape = Some(value)),
    );

    let part = form.group(is(3));
    let change = {
        let (get, set) = (Rc::clone(&get), Rc::clone(&set));
        Rc::new(move |editor: &mut S::Editor, change: &dyn Fn(&mut PatternFill)| {
            if let Some(mut pattern) = pattern(get(editor)) {
                change(&mut pattern);
                set(editor, Fill::Pattern(Box::new(pattern)));
            }
        })
    };
    add_patterns(&part, &get, &change);
    for (text, is_front) in [("Foreground", true), ("Background", false)] {
        let (read, write) = (Rc::clone(&get), Rc::clone(&change));
        part.color(
            text,
            None,
            move |editor| {
                let pattern = pattern(read(editor))?;
                Some(palette_color::<S>(editor, if is_front { &pattern.foreground } else { &pattern.background }, None))
            },
            move |editor, color| {
                let Some(color) = color.to_drawing() else { return };
                write(editor, &|pattern| {
                    *if is_front { &mut pattern.foreground } else { &mut pattern.background } = color.clone();
                });
            },
        );
    }

    let part = form.group(is(4));
    if let Some(pick) = pick_picture {
        part.add(button("Picture from File…", move || pick()));
    }
    let (read, write) = (Rc::clone(&get), Rc::clone(&set));
    part.number(
        "Transparency",
        Number::PERCENT,
        move |editor| match read(editor)?.0 {
            Fill::Picture(picture) => Some(100.0 - picture.blip.opacity() * 100.0),
            _ => None,
        },
        {
            let read = Rc::clone(&get);
            move |editor, percent| {
                if let Some((Fill::Picture(mut picture), _)) = read(editor) {
                    picture.blip.set_opacity(1.0 - percent / 100.0);
                    write(editor, Fill::Picture(picture));
                }
            }
        },
    );
}

/// The color and the transparency of a solid fill.
pub fn add_solid<S: FormatSession>(form: &Form<S>, place: &FillPlace<S::Editor>, name: &str) {
    let FillPlace { get, set, .. } = place.clone();
    let (read, write) = (Rc::clone(&get), Rc::clone(&set));
    form.color(
        name,
        None,
        {
            let read = Rc::clone(&get);
            move |editor| match read(editor)? {
                (Fill::Solid(color), style) => Some(palette_color::<S>(editor, &color, style)),
                _ => None,
            }
        },
        move |editor, color| {
            let old = match read(editor) {
                Some((Fill::Solid(color), _)) => Some(color),
                _ => None,
            };
            if let Some(color) = recolored(color, old.as_ref()) {
                write(editor, Fill::Solid(color));
            }
        },
    );
    let (read, write) = (Rc::clone(&get), set);
    form.number(
        "Transparency",
        Number::PERCENT,
        move |editor| match read(editor)?.0 {
            Fill::Solid(color) => Some(100.0 - opacity(&color)),
            _ => None,
        },
        move |editor, percent| {
            if let Some((fill @ Fill::Solid(_), style)) = get(editor) {
                write(editor, Fill::Solid(with_opacity(first_color(&fill, style), 100.0 - percent)));
            }
        },
    );
}

type ChangeGradient<E> = Rc<dyn Fn(&mut E, &dyn Fn(&mut GradientFill))>;

/// The bar with the stops of a gradient, and the values of the one that is chosen.
fn add_stops<S: FormatSession>(
    form: &Form<S>,
    get: &GetFill<S::Editor>,
    change: &Rc<impl Fn(&mut S::Editor, &dyn Fn(&mut GradientFill)) + 'static>,
) {
    let change: ChangeGradient<S::Editor> = Rc::clone(change) as _;
    let bar = GradientBar::new();
    form.row("Stops", bar.clone());
    let selected = Rc::new(Cell::new(0_usize));
    let (own, read) = (bar.clone(), Rc::clone(get));
    let shown = Rc::clone(&selected);
    form.on_update(move |editor| {
        let stops = gradient(read(editor)).map(|gradient| gradient.stops).unwrap_or_default();
        shown.set(shown.get().min(stops.len().saturating_sub(1)));
        let stops =
            stops.iter().map(|stop| (f64::from(stop.position) / 100_000.0, S::resolve(editor, &stop.color, None)));
        own.set_stops(stops.collect(), shown.get());
    });
    let (own, index) = (form.clone(), Rc::clone(&selected));
    bar.selected(move |stop| {
        index.set(stop);
        own.update();
    })
    .detach();
    let (own, write) = (form.clone(), Rc::clone(&change));
    bar.changed(move |change| {
        let Some(session) = own.session() else { return };
        session.edit(|editor| {
            write(editor, &|gradient| match change {
                StopChange::Move(stop, position) => {
                    if let Some(stop) = gradient.stops.get_mut(stop) {
                        stop.position = (position * 100_000.0).round() as i32;
                    }
                }
                StopChange::Add(position) => {
                    let position = (position * 100_000.0).round() as i32;
                    let near = gradient.stops.iter().min_by_key(|stop| (stop.position - position).abs()).cloned();
                    if let Some(near) = near {
                        gradient.stops.push(GradientStop { position, ..near });
                    }
                }
                StopChange::Remove(stop) => {
                    if gradient.stops.len() > 2 && stop < gradient.stops.len() {
                        gradient.stops.remove(stop);
                    }
                }
            });
        });
    })
    .detach();
    let (read, write, index, own) = (Rc::clone(get), Rc::clone(&change), Rc::clone(&selected), Rc::clone(&selected));
    form.color(
        "Color",
        None,
        move |editor| {
            let gradient = gradient(read(editor))?;
            Some(palette_color::<S>(editor, &gradient.stops.get(index.get())?.color, None))
        },
        move |editor, color| {
            write(editor, &|gradient| {
                if let Some(stop) = gradient.stops.get_mut(own.get()) {
                    if let Some(color) = recolored(color, Some(&stop.color)) {
                        stop.color = color;
                    }
                }
            });
        },
    );
    let (read, write, index, own) = (Rc::clone(get), Rc::clone(&change), Rc::clone(&selected), Rc::clone(&selected));
    form.number(
        "Position",
        Number::PERCENT,
        move |editor| Some(f64::from(gradient(read(editor))?.stops.get(index.get())?.position) / 1_000.0),
        move |editor, percent| {
            write(editor, &|gradient| {
                if let Some(stop) = gradient.stops.get_mut(own.get()) {
                    stop.position = (percent * 1_000.0).round() as i32;
                }
            });
        },
    );
    let (read, write, index, own) = (Rc::clone(get), change, Rc::clone(&selected), selected);
    form.number(
        "Transparency",
        Number::PERCENT,
        move |editor| Some(100.0 - opacity(&gradient(read(editor))?.stops.get(index.get())?.color)),
        move |editor, percent| {
            write(editor, &|gradient| {
                if let Some(stop) = gradient.stops.get_mut(own.get()) {
                    stop.color = with_opacity(stop.color.clone(), 100.0 - percent);
                }
            });
        },
    );
}

/// The gallery of patterns.
fn add_patterns<S: FormatSession>(
    form: &Form<S>,
    get: &GetFill<S::Editor>,
    change: &Rc<impl Fn(&mut S::Editor, &dyn Fn(&mut PatternFill)) + 'static>,
) {
    let gallery = TileGallery::new();
    gallery.set_tile_size(28.0, 28.0);
    let tile = |(kind, _): &(PatternKind, &str)| {
        let rows = kind.rows();
        Tile::new(words(&format!("{kind:?}")), move |context, rect| {
            let area = rect.inflate(-2.0);
            let (front, back) = (solid(Color::from_rgb(0x40, 0x40, 0x40)), solid(Color::from_rgb(255, 255, 255)));
            context.draw_rectangle(Some(&back), None, area, 0.0, 0.0, &Default::default());
            // The pattern three times beside each other, a pixel for each bit.
            for y in 0..area.height as usize {
                let row = rows[y % 8];
                let mut start = None;
                for x in 0..=area.width as usize {
                    let is_set = x < area.width as usize && row & (0x80 >> (x % 8)) != 0;
                    match (start, is_set) {
                        (None, true) => start = Some(x),
                        (Some(from), false) => {
                            let run = Rect::new(area.x + from as f64, area.y + y as f64, (x - from) as f64, 1.0);
                            context.draw_rectangle(Some(&front), None, run, 0.0, 0.0, &Default::default());
                            start = None;
                        }
                        _ => {}
                    }
                }
            }
        })
    };
    gallery.set_tiles(PatternKind::NAMES.iter().map(tile).collect());
    form.add(gallery.clone());
    let (own, write) = (form.clone(), Rc::clone(change));
    gallery
        .picked(move |index| {
            let (Some(session), Some((kind, _))) = (own.session(), PatternKind::NAMES.get(index)) else { return };
            session.edit(|editor| write(editor, &|pattern| pattern.kind = *kind));
        })
        .detach();
    let read = Rc::clone(get);
    form.on_update(move |editor| {
        let kind = pattern(read(editor)).map(|pattern| pattern.kind);
        gallery.set_selected(PatternKind::NAMES.iter().position(|(known, _)| Some(*known) == kind));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::Rect;

    #[test]
    fn a_direction_has_its_tile_around_its_point() {
        let shape = Rect::new(10.0, 20.0, 100.0, 50.0);
        let points = [(60.0, 45.0), (10.0, 20.0), (110.0, 20.0), (10.0, 70.0), (110.0, 70.0)];
        for (index, point) in points.into_iter().enumerate() {
            let (focus, tile) = direction(index);
            for center in [focus.within(shape).center(), tile.within(shape).center()] {
                assert_eq!((center.x, center.y), point, "{}", DIRECTIONS[index]);
            }
        }
    }
}
