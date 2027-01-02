//! The order of shapes, groups, and lining shapes up.

use super::shapes::{direction, ungrouped};
use super::{Editor, Selection};
use crate::model::diagram::is_part;
use crate::model::{Shape, ShapeContent, ShapeLock, Sheet};
use ferroui_drawingml::transform::Transform2D;
use ferroui_geometry::Rect;
use ferroui_openxml::units::{emu_to_pixels, pixels_to_emu};
use std::sync::Arc;

/// Where a shape goes between the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Forward,
    Backward,
    ToFront,
    ToBack,
}

/// What shapes are lined up at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alignment {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

/// The shapes next to a shape: those of its group, or those of the sheet.
fn siblings<T>(sheet: &mut Sheet, id: u32, change: impl FnOnce(&mut Vec<Arc<Shape>>) -> T) -> Option<T> {
    let path = sheet.path(id);
    match path.len() {
        0 => None,
        1 => Some(change(&mut sheet.shapes)),
        length => {
            let group = path[length - 2].id;
            sheet.change_shape(group, |group| group.children_mut().map(change)).flatten()
        }
    }
}

impl Editor {
    /// Moves the selected shapes to the front or to the back, or one step there.
    pub fn order_shapes(&mut self, order: Order) -> bool {
        let selected = self.selected();
        self.run("Arrange", None, |editor| {
            let ids: Vec<u32> = selected.iter().map(|laid| laid.shape.id).collect();
            let changed = editor.change_sheet(|sheet| {
                let Some(first) = ids.first() else { return false };
                let reorder = |shapes: &mut Vec<Arc<Shape>>| {
                    let before: Vec<u32> = shapes.iter().map(|shape| shape.id).collect();
                    let is_moved = |shape: &Arc<Shape>| ids.contains(&shape.id);
                    match order {
                        // Both sorts keep the order among the moved shapes and among the others.
                        Order::ToFront => shapes.sort_by_key(is_moved),
                        Order::ToBack => shapes.sort_by_key(|shape| !is_moved(shape)),
                        Order::Forward => {
                            for index in (0..shapes.len().saturating_sub(1)).rev() {
                                if is_moved(&shapes[index]) && !is_moved(&shapes[index + 1]) {
                                    shapes.swap(index, index + 1);
                                }
                            }
                        }
                        Order::Backward => {
                            for index in 1..shapes.len() {
                                if is_moved(&shapes[index]) && !is_moved(&shapes[index - 1]) {
                                    shapes.swap(index, index - 1);
                                }
                            }
                        }
                    }
                    shapes.iter().map(|shape| shape.id).ne(before)
                };
                siblings(sheet, *first, reorder).unwrap_or(false)
            });
            changed == Some(true)
        })
    }

    /// Puts a shape in front of another one in the order, as in the selection pane. `None` is behind
    /// all others.
    pub fn move_in_order(&mut self, shape: u32, above: Option<u32>) -> bool {
        self.run("Arrange", None, |editor| {
            let changed = editor.change_sheet(|sheet| {
                siblings(sheet, shape, |shapes| {
                    let Some(from) = shapes.iter().position(|known| known.id == shape) else { return false };
                    let moved = shapes.remove(from);
                    let to = above.and_then(|above| shapes.iter().position(|known| known.id == above));
                    let to = to.map_or(0, |index| index + 1);
                    shapes.insert(to, moved);
                    to != from
                })
            });
            changed.flatten() == Some(true)
        })
    }

    /// Whether the selected shapes can be one group.
    pub fn can_group(&self) -> bool {
        let sheet = self.sheet();
        let selected = self.selected();
        selected.len() > 1
            && selected.iter().all(|laid| {
                let shape = &laid.shape;
                sheet.path(shape.id).len() == 1
                    && shape.placeholder.is_none()
                    && !matches!(shape.content, ShapeContent::Table(_))
                    && !shape.is_locked(ShapeLock::Group)
            })
    }

    /// Makes one group of the selected shapes, where the frontmost one of them is.
    pub fn group(&mut self) -> bool {
        if !self.can_group() {
            return false;
        }
        let ids = self.state.selection.shapes.clone();
        self.run("Group", None, |editor| {
            let id = editor.change_sheet(|sheet| {
                let mut members = Vec::new();
                let mut rest: Vec<Arc<Shape>> = Vec::new();
                let mut place = 0;
                for shape in std::mem::take(&mut sheet.shapes) {
                    if ids.contains(&shape.id) {
                        members.push(shape);
                        place = rest.len();
                    } else {
                        rest.push(shape);
                    }
                }
                sheet.shapes = rest;
                let bounds = members.iter().filter_map(|shape| shape.transform()).map(|place| place.outer_bounds());
                let bounds = bounds.map(|bounds| bounds.to_pixels()).reduce(|one, two| one.union(two));
                let bounds = ferroui_drawingml::transform::EmuRect::from_pixels(bounds.unwrap_or_default());
                let mut group = Shape::group(members, bounds);
                let mut free = sheet.free_id();
                group.children().iter().for_each(|child| {
                    child.visit(&mut |shape| {
                        if !is_part(shape.id) {
                            free = free.max(shape.id + 1);
                        }
                    })
                });
                group.id = free;
                group.name = format!("Group {}", free - 1).as_str().into();
                sheet.shapes.insert(place, Arc::new(group));
                free
            });
            editor.state.selection = id.map(Selection::shape).unwrap_or_default();
            id.is_some()
        })
    }

    /// The shapes that were in a group with a selected one, when they are still beside each other.
    fn former_group(&self) -> Option<Vec<u32>> {
        let sheet = self.sheet();
        let selected = &self.state.selection.shapes;
        let (_, members) = self
            .ungrouped
            .iter()
            .rev()
            .find(|(uri, members)| *uri == sheet.uri && members.iter().any(|id| selected.contains(id)))?;
        let members: Vec<u32> = members.iter().copied().filter(|id| sheet.path(*id).len() == 1).collect();
        (members.len() > 1).then_some(members)
    }

    /// Whether a selected shape was in a group before.
    pub fn can_regroup(&self) -> bool {
        self.former_group().is_some()
    }

    /// Makes a group again of the shapes that were one with a selected shape.
    pub fn regroup(&mut self) -> bool {
        let Some(members) = self.former_group() else { return false };
        self.run("Regroup", None, |editor| {
            editor.state.selection = Selection::shapes(members);
            editor.group()
        })
    }

    /// Takes the selected groups apart.
    pub fn ungroup(&mut self) -> bool {
        if self.diagram_id().is_some() {
            return self.diagram_to_shapes();
        }
        let groups: Vec<u32> =
            self.selected().iter().filter(|laid| laid.shape.is_group()).map(|laid| laid.shape.id).collect();
        let mut apart = Vec::new();
        let is_changed = self.run("Ungroup", None, |editor| {
            let mut selected = Vec::new();
            editor.change_sheet(|sheet| {
                for group in &groups {
                    siblings(sheet, *group, |shapes| {
                        let Some(index) = shapes.iter().position(|shape| shape.id == *group) else { return };
                        let group = shapes.remove(index);
                        let place = group.transform().unwrap_or_default();
                        let fill = group.properties.fill.clone();
                        let children = group.children().iter().map(|child| {
                            let mut child = ungrouped(child, &place);
                            // A fill that was the one of the group is now that of each shape.
                            let uses_group = child.properties.fill == Some(ferroui_drawingml::fill::Fill::Group);
                            if let (true, Some(fill)) = (uses_group, &fill) {
                                Arc::make_mut(&mut child).properties_mut().fill = Some(fill.clone());
                            }
                            selected.push(child.id);
                            child
                        });
                        let children: Vec<Arc<Shape>> = children.collect();
                        apart.push(children.iter().map(|child| child.id).collect::<Vec<u32>>());
                        shapes.splice(index..index, children);
                    });
                }
                super::shapes::clean_up(sheet);
            });
            let is_changed = !selected.is_empty();
            editor.state.selection = Selection::shapes(selected);
            is_changed
        });
        let uri = self.sheet().uri.clone();
        self.ungrouped.extend(apart.into_iter().map(|members| (uri.clone(), members)));
        is_changed
    }

    /// Lines the selected shapes up with each other, or with the sheet when there is only one or
    /// `to_sheet` is set.
    pub fn align_shapes(&mut self, alignment: Alignment, to_sheet: bool) -> bool {
        let selected = self.selected();
        let bounds: Vec<Rect> = selected.iter().map(|laid| laid.bounds()).collect();
        let (width, height) = self.document().sheet_size(self.view());
        let sheet = Rect::new(0.0, 0.0, emu_to_pixels(width), emu_to_pixels(height));
        let all = if to_sheet || selected.len() < 2 {
            sheet
        } else {
            bounds.iter().copied().reduce(|one, two| one.union(two)).unwrap_or(sheet)
        };
        let moves: Vec<(f64, f64)> = bounds
            .iter()
            .map(|own| match alignment {
                Alignment::Left => (all.x - own.x, 0.0),
                Alignment::Center => (all.center().x - own.center().x, 0.0),
                Alignment::Right => (all.right() - own.right(), 0.0),
                Alignment::Top => (0.0, all.y - own.y),
                Alignment::Middle => (0.0, all.center().y - own.center().y),
                Alignment::Bottom => (0.0, all.bottom() - own.bottom()),
            })
            .collect();
        self.move_each("Align", &moves)
    }

    /// Makes the spaces between the selected shapes the same, or those on the sheet.
    pub fn distribute_shapes(&mut self, is_vertical: bool, to_sheet: bool) -> bool {
        let selected = self.selected();
        let (width, height) = self.document().sheet_size(self.view());
        let sheet = if is_vertical { emu_to_pixels(height) } else { emu_to_pixels(width) };
        let spans: Vec<(f64, f64)> = selected
            .iter()
            .map(|laid| {
                let bounds = laid.bounds();
                if is_vertical {
                    (bounds.y, bounds.height)
                } else {
                    (bounds.x, bounds.width)
                }
            })
            .collect();
        let to_sheet = to_sheet || spans.len() < 3;
        if spans.is_empty() || (spans.len() < 3 && !to_sheet) {
            return false;
        }
        let start = if to_sheet { 0.0 } else { spans.iter().map(|span| span.0).fold(f64::INFINITY, f64::min) };
        let end =
            if to_sheet { sheet } else { spans.iter().map(|span| span.0 + span.1).fold(f64::NEG_INFINITY, f64::max) };
        let free = end - start - spans.iter().map(|span| span.1).sum::<f64>();
        // On the sheet there is a space before the first and after the last one too.
        let count = if to_sheet { spans.len() + 1 } else { spans.len() - 1 };
        let space = free / count as f64;
        let mut order: Vec<usize> = (0..spans.len()).collect();
        let middle = |index: &usize| spans[*index].0 + spans[*index].1 / 2.0;
        order.sort_by(|one, two| middle(one).total_cmp(&middle(two)));
        let mut moves = vec![(0.0, 0.0); spans.len()];
        let mut at = if to_sheet { start + space } else { start };
        for index in order {
            let moved = at - spans[index].0;
            moves[index] = if is_vertical { (0.0, moved) } else { (moved, 0.0) };
            at += spans[index].1 + space;
        }
        self.move_each("Distribute", &moves)
    }

    fn move_each(&mut self, name: &'static str, moves: &[(f64, f64)]) -> bool {
        self.run(name, None, |editor| {
            let places = editor.selected().into_iter().zip(moves).filter_map(|(laid, moved)| {
                let own = direction(*moved, laid.around().try_invert()?);
                let mut place: Transform2D = laid.transform;
                place.bounds.x += pixels_to_emu(own.0);
                place.bounds.y += pixels_to_emu(own.1);
                (place != laid.transform).then_some((laid.shape.id, place))
            });
            let places: Vec<_> = places.collect();
            editor.set_transforms(&places);
            !places.is_empty()
        })
    }
}
