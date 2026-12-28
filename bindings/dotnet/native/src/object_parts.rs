//! The collections objects have their parts in, for .NET, which has the same: the stops of a gradient, the parts of a group, the figures of a
//! path and their segments, the points of lines, the items of a native menu and the tray icons of an application.
//!
//! Each is reached through the part of its class ([`crate::class_parts`]), so a program the library is linked into has those of the classes it uses.

use crate::store::taking;
use ferroui_base::media::{DrawingGroup, GeometryGroup, GradientBrush, MediaCollection, PathFigure, PathFigures, PathGeometry, PathSegments, Points, PolyBezierSegment, PolyLineSegment, PolylineGeometry, TransformGroup};
use ferroui_base::{FerroObject, ObjectType, Ref, Upcast};
use ferroui_capi::{handle_of, object_of, FerroHandle, FerroStatus, FERRO_TYPE_MISMATCH};
use ferroui_controls::{Application, NativeMenu, NativeMenuItemBase, TrayIcon, TrayIcons};

/// The collection of one object.
pub(crate) trait PartList {
    /// Puts parts in the place of `removed` others from `index`, of all for a negative number.
    fn put(&self, index: i64, removed: i64, parts: &[FerroHandle]) -> FerroStatus;

    /// The parts as handles that are the caller's, or the numbers of points; `None` for one nobody reads.
    fn all(&self) -> Option<Vec<FerroHandle>>;
}

/// Calls a function with the collection of an object, and answers whether the object has one of this kind.
pub(crate) type PartsOf = fn(&Ref<FerroObject>, &mut dyn FnMut(&dyn PartList)) -> bool;

/// The objects of `parts` that are of the class of the list.
fn coming<T: ObjectType>(parts: &[FerroHandle]) -> impl Iterator<Item = Ref<T>> + '_ {
    parts.iter().filter_map(|part| object_of(*part)?.cast::<T>())
}

/// The place in a list of `count`, and how many go there.
fn range(index: i64, removed: i64, count: usize) -> (usize, usize) {
    let at = if removed < 0 { 0 } else { usize::try_from(index).unwrap_or(0).min(count) };
    (at, usize::try_from(removed).unwrap_or(usize::MAX).min(count - at))
}

fn handles<T: ObjectType + Upcast<FerroObject>>(parts: impl IntoIterator<Item = Ref<T>>) -> Vec<FerroHandle> {
    parts.into_iter().filter_map(|part| handle_of(part.upcast())).collect()
}

impl<T: ObjectType + Upcast<FerroObject>> PartList for MediaCollection<Ref<T>> {
    fn put(&self, index: i64, removed: i64, parts: &[FerroHandle]) -> FerroStatus {
        crate::managed::status_of(|| {
            let (at, gone) = range(index, removed, self.len());
            if removed < 0 {
                self.clear();
            } else {
                (0..gone).for_each(|_| self.remove_at(at));
            }
            if at == self.len() {
                self.add_range(coming(parts));
            } else {
                coming(parts).enumerate().for_each(|(offset, part)| self.insert(at + offset, part));
            }
        })
    }

    fn all(&self) -> Option<Vec<FerroHandle>> {
        Some(handles(self.iter()))
    }
}

fn with_list<T: ObjectType + Upcast<FerroObject>>(list: &MediaCollection<Ref<T>>, with: &mut dyn FnMut(&dyn PartList)) {
    with(list);
}

macro_rules! collections {
    ($($function:ident: $class:ty, $list:ident;)*) => {
        $(pub(crate) fn $function(owner: &Ref<FerroObject>, with: &mut dyn FnMut(&dyn PartList)) -> bool {
            owner.cast::<$class>().map(|owner| with_list(&owner.$list(), with)).is_some()
        })*
    };
}

collections! {
    stops_of_gradient: GradientBrush, gradient_stops;
    drawings_of_group: DrawingGroup, children;
    transforms_of_group: TransformGroup, children;
    geometries_of_group: GeometryGroup, children;
}

/// The figures of a path, which gets its list with the first of them.
struct Figures(Ref<PathGeometry>);

impl PartList for Figures {
    fn put(&self, index: i64, removed: i64, parts: &[FerroHandle]) -> FerroStatus {
        let figures = self.0.figures().unwrap_or_else(|| {
            let figures = PathFigures::new();
            taking((*self.0).upcast(), PathGeometry::figures_property().as_property(), || self.0.set_figures(Some(figures.clone())));
            figures
        });
        figures.put(index, removed, parts)
    }

    fn all(&self) -> Option<Vec<FerroHandle>> {
        Some(self.0.figures().map_or_else(Vec::new, |figures| handles(figures.iter())))
    }
}

pub(crate) fn figures_of_path(owner: &Ref<FerroObject>, with: &mut dyn FnMut(&dyn PartList)) -> bool {
    owner.cast::<PathGeometry>().map(|path| with(&Figures(path))).is_some()
}

/// The segments of a figure, which gets its list with the first of them.
struct Segments(Ref<PathFigure>);

impl PartList for Segments {
    fn put(&self, index: i64, removed: i64, parts: &[FerroHandle]) -> FerroStatus {
        let segments = self.0.segments().unwrap_or_else(|| {
            let segments = PathSegments::new();
            taking((*self.0).upcast(), PathFigure::segments_property().as_property(), || self.0.set_segments(Some(segments.clone())));
            segments
        });
        segments.put(index, removed, parts)
    }

    fn all(&self) -> Option<Vec<FerroHandle>> {
        Some(self.0.segments().map_or_else(Vec::new, |segments| handles(segments.iter())))
    }
}

pub(crate) fn segments_of_figure(owner: &Ref<FerroObject>, with: &mut dyn FnMut(&dyn PartList)) -> bool {
    owner.cast::<PathFigure>().map(|figure| with(&Segments(figure))).is_some()
}

/// The points of lines or curves, which .NET sets as numbers (`ferro_avalonia_set_numbers`) and reads here.
struct PointList(Option<Points>);

impl PartList for PointList {
    fn put(&self, _: i64, _: i64, _: &[FerroHandle]) -> FerroStatus {
        FERRO_TYPE_MISMATCH
    }

    fn all(&self) -> Option<Vec<FerroHandle>> {
        Some(self.0.as_ref()?.iter().flat_map(|point| [point.x.to_bits(), point.y.to_bits()]).collect())
    }
}

pub(crate) fn points_of_geometry(owner: &Ref<FerroObject>, with: &mut dyn FnMut(&dyn PartList)) -> bool {
    owner.cast::<PolylineGeometry>().map(|lines| with(&PointList(Some(lines.points())))).is_some()
}

pub(crate) fn points_of_lines(owner: &Ref<FerroObject>, with: &mut dyn FnMut(&dyn PartList)) -> bool {
    owner.cast::<PolyLineSegment>().map(|lines| with(&PointList(Some(lines.points())))).is_some()
}

pub(crate) fn points_of_curves(owner: &Ref<FerroObject>, with: &mut dyn FnMut(&dyn PartList)) -> bool {
    owner.cast::<PolyBezierSegment>().map(|curves| with(&PointList(curves.points()))).is_some()
}

/// The items of a native menu. One that has a menu is refused before anything changes.
struct Items(Ref<NativeMenu>);

/// Refuses an item that is in a menu, as FerroUI refuses what an object cannot do now.
fn free(menu: &Ref<NativeMenu>, item: &Ref<NativeMenuItemBase>) {
    if let Some(parent) = item.parent() {
        ferroui_base::refuse!(State, (), "The menu item {item:?} already has a parent {parent:?} while trying to add it as a child of {menu:?}.");
    }
}

impl PartList for Items {
    fn put(&self, index: i64, removed: i64, parts: &[FerroHandle]) -> FerroStatus {
        crate::managed::status_of(|| {
            let (items, coming) = (self.0.items(), coming::<NativeMenuItemBase>(parts).collect::<Vec<_>>());
            let (at, gone) = range(index, removed, items.count());
            let leaving = items.snapshot()[at..at + gone].to_vec();
            for item in coming.iter().filter(|item| !leaving.contains(item)) {
                ferroui_base::unless_refused!(free(&self.0, item), return);
            }
            items.remove_range(at, gone);
            items.insert_range(at, coming);
        })
    }

    fn all(&self) -> Option<Vec<FerroHandle>> {
        Some(handles(self.0.items().snapshot().iter().cloned()))
    }
}

pub(crate) fn items_of_menu(owner: &Ref<FerroObject>, with: &mut dyn FnMut(&dyn PartList)) -> bool {
    owner.cast::<NativeMenu>().map(|menu| with(&Items(menu))).is_some()
}

/// Refuses a part the collection of an object does not take: an item of a native menu that is in one. Every other one takes all.
pub(crate) fn allow(owner: &Ref<FerroObject>, part: &Ref<FerroObject>) {
    if let (Some(menu), Some(item)) = (owner.cast::<NativeMenu>(), part.cast::<NativeMenuItemBase>()) {
        free(&menu, &item);
    }
}

/// The tray icons of an application, which are in the part of the icons: every program has an application.
struct Icons(Ref<Application>);

impl PartList for Icons {
    fn put(&self, index: i64, removed: i64, parts: &[FerroHandle]) -> FerroStatus {
        crate::managed::status_of(|| {
            let icons = TrayIcon::get_icons(&self.0).unwrap_or_else(|| {
                let icons = TrayIcons::new();
                TrayIcon::set_icons(&self.0, Some(icons.clone()));
                icons
            });
            let (at, gone) = range(index, removed, icons.count());
            icons.remove_range(at, gone);
            icons.insert_range(at, coming::<TrayIcon>(parts).collect::<Vec<_>>());
        })
    }

    fn all(&self) -> Option<Vec<FerroHandle>> {
        None
    }
}

pub(crate) fn icons_of_application(owner: &Ref<FerroObject>, with: &mut dyn FnMut(&dyn PartList)) -> bool {
    owner.cast::<Application>().map(|application| with(&Icons(application))).is_some()
}
