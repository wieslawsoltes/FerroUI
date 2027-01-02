//! `ShapeNodes` and `ShapeNode`: the points of a freeform, with those that bend its curves.

use super::{this, DrawnObject};
use ferroui_drawingml::geometry::{NodeIndex, NodeKind, Outline, PathNode};
use ferroui_geometry::Point;
use ferroui_visualbasic_runtime::{
    Array, Call, CallKind, ClassBuilder, Fault, HostObject, Items, Library, Object, Outcome, Value,
};
use std::rc::Rc;

/// The points of a freeform.
#[derive(Clone)]
pub struct ShapeNodes(pub Rc<dyn DrawnObject>);

/// A point, by its number from 1.
struct ShapeNode(ShapeNodes, i32);

impl HostObject for ShapeNodes {
    fn class(&self) -> (&'static str, &'static str) {
        (self.0.library(), "ShapeNodes")
    }
}

impl HostObject for ShapeNode {
    fn class(&self) -> (&'static str, &'static str) {
        (self.0 .0.library(), "ShapeNode")
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    /// The outline goes through it.
    On,
    /// The end of a closed figure, which is its beginning.
    End,
    /// It bends the curve behind the point of the outline.
    After,
    /// It bends the curve before the point of the outline.
    Before,
}

/// The points in the order of the outline, each with the one that it belongs to.
fn points_of(outline: &Outline) -> Vec<(NodeIndex, Role, Point)> {
    let mut all = Vec::new();
    for (path, own) in outline.paths.iter().enumerate() {
        for (figure, own) in own.figures.iter().enumerate() {
            let at = |node| NodeIndex { path, figure, node };
            let Some(first) = own.nodes.first() else { continue };
            all.push((at(0), Role::On, first.at));
            for from in 0..own.segments() {
                let to = (from + 1) % own.nodes.len();
                if outline.is_curve(at(from)) == Some(true) {
                    let (one, two) = (own.nodes[from], own.nodes[to]);
                    all.push((at(from), Role::After, one.after.unwrap_or(one.at)));
                    all.push((at(to), Role::Before, two.before.unwrap_or(two.at)));
                }
                all.push((at(to), if to == 0 { Role::End } else { Role::On }, own.nodes[to].at));
            }
        }
    }
    all
}

impl ShapeNodes {
    fn point(&self, index: i32) -> Outcome<(Outline, NodeIndex, Role, Point)> {
        let outline = self.0.outline()?;
        let all = points_of(&outline);
        let at = usize::try_from(index - 1).ok().and_then(|at| all.get(at)).copied();
        let (at, role, point) =
            at.ok_or_else(|| Fault::application("The index into the specified collection is out of bounds."))?;
        Ok((outline, at, role, point))
    }

    fn change(&self, index: i32, change: impl FnOnce(&mut Outline, NodeIndex, Role) -> bool) -> Outcome<()> {
        let (mut outline, at, role, _) = self.point(index)?;
        if !change(&mut outline, at, role) {
            return Err(Fault::application("The specified value is out of range."));
        }
        self.0.set_outline(&outline)
    }

    /// `Vertices`: a table with the places of all points.
    pub fn vertices(&self) -> Outcome {
        let all = points_of(&self.0.outline()?);
        let value = |row: usize, column: usize| {
            let point = all[row].2;
            Value::Single(if column == 0 { point.x } else { point.y } as f32)
        };
        Ok(Value::Array(Rc::new(Array::table(all.len(), 2, value))))
    }
}

fn kind_of(number: i32) -> Outcome<NodeKind> {
    Ok(match number {
        0 | 3 => NodeKind::Smooth,
        1 => NodeKind::Corner,
        2 => NodeKind::Straight,
        _ => return Err(Fault::argument()),
    })
}

fn set_position(call: &mut Call<'_>, nodes: &ShapeNodes) -> Outcome<()> {
    let (index, to) = (call.long(0)?, Point::new(call.number(1)?, call.number(2)?));
    nodes.change(index, |outline, at, role| match role {
        Role::On | Role::End => outline.move_node(at, to),
        Role::After | Role::Before => {
            let kind = outline.node(at).map_or(NodeKind::Corner, PathNode::kind);
            outline.move_handle(at, role == Role::After, to, kind)
        }
    })
}

fn insert(call: &mut Call<'_>, nodes: &ShapeNodes) -> Outcome<()> {
    let (index, is_curve, editing) = (call.long(0)?, call.long(1)? == 1, call.long(2)?);
    let mut point = |at: usize| Ok::<_, Fault>(Point::new(call.number(at)?, call.number(at + 1)?));
    let first = point(3)?;
    // A curve with corners says itself how it bends.
    let handles = if is_curve && editing == 1 { Some((point(5)?, point(7)?)) } else { None };
    nodes.change(index, |outline, at, role| {
        let Some(figure) = outline.paths.get_mut(at.path).and_then(|path| path.figures.get_mut(at.figure)) else {
            return false;
        };
        let count = figure.nodes.len();
        // What bends the curve to a point comes before it, and the last point of a closed figure is its
        // first one.
        let from = match role {
            Role::On | Role::After => at.node,
            Role::Before => (at.node + count - 1) % count,
            Role::End => count - 1,
        };
        let next = figure.nodes.get((from + 1) % count).filter(|_| from + 1 < count || figure.is_closed).map(|own| own.at);
        let before = figure.nodes[from].at;
        // A curve that began here goes on from the new point.
        let after = figure.nodes[from].after.take();
        let new = match handles {
            Some((two, to)) => {
                figure.nodes[from].after = Some(first);
                PathNode { at: to, before: Some(two), after }
            }
            None if is_curve => {
                // It goes through the point in the direction of its neighbours.
                let next = next.unwrap_or(first);
                let way = ((next.x - before.x) / 6.0, (next.y - before.y) / 6.0);
                let third = Point::new(before.x + (first.x - before.x) / 3.0, before.y + (first.y - before.y) / 3.0);
                figure.nodes[from].after = after.or(Some(third));
                PathNode {
                    at: first,
                    before: Some(Point::new(first.x - way.0, first.y - way.1)),
                    after: (next != first).then(|| Point::new(first.x + way.0, first.y + way.1)),
                }
            }
            None => PathNode { at: first, before: None, after },
        };
        figure.nodes.insert(from + 1, new);
        true
    })
}

fn common<T: HostObject>(class: &mut ClassBuilder<'_, T>, own: fn(&T) -> &ShapeNodes, parent: fn(&T) -> Object) {
    class.member(CallKind::Get, "Application As Object", move |call| {
        Ok(own(this::<T>(call.this.as_ref())?).0.application().into())
    });
    class.member(CallKind::Get, "Parent As Object", move |call| Ok(parent(this::<T>(call.this.as_ref())?).into()));
}

pub(super) fn add(library: &mut Library) {
    library.class::<ShapeNodes>("ShapeNodes", |class| {
        common(class, |this| this, |this| this.0.parent());
        class
            .function("Item(Index) As ShapeNode", |call, this| {
                let index = call.long(0)?;
                this.point(index)?;
                Ok(Object::new(ShapeNode(this.clone(), index)).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(points_of(&this.0.outline()?).len() as i32)))
            .items(|_, this| {
                let count = points_of(&this.0.outline()?).len() as i32;
                let nodes = this.clone();
                let mut all = (1..=count).map(move |index| Object::new(ShapeNode(nodes.clone(), index)).into());
                let items: Items = Box::new(move |_| Ok(all.next()));
                Ok(items)
            })
            .method("SetPosition(Index As Long, X1 As Single, Y1 As Single)", set_position)
            .method("SetEditingType(Index As Long, EditingType As MsoEditingType)", |call, this| {
                let (index, kind) = (call.long(0)?, kind_of(call.long(1)?)?);
                this.change(index, |outline, at, _| outline.set_kind(at, kind))
            })
            .method("SetSegmentType(Index As Long, SegmentType As MsoSegmentType)", |call, this| {
                let (index, is_curve) = (call.long(0)?, call.long(1)? == 1);
                this.change(index, |outline, at, role| {
                    let at = if role == Role::Before { outline.next(at, true).unwrap_or(at) } else { at };
                    outline.set_curved(at, is_curve)
                })
            })
            .method("Delete(Index As Long)", |call, this| {
                let index = call.long(0)?;
                this.change(index, |outline, at, _| outline.remove(at))
            })
            .method(
                "Insert(Index As Long, SegmentType As MsoSegmentType, EditingType As MsoEditingType, X1 As Single, \
                 Y1 As Single, [X2 As Single], [Y2 As Single], [X3 As Single], [Y3 As Single])",
                insert,
            );
    });
    library.class::<ShapeNode>("ShapeNode", |class| {
        common(class, |this| &this.0, |this| Object::new(this.0.clone()));
        class
            .get("Points", |_, this| {
                let point = this.0.point(this.1)?.3;
                let value = |_, column| Value::Single(if column == 0 { point.x } else { point.y } as f32);
                Ok(Value::Array(Rc::new(Array::table(1, 2, value))))
            })
            .get("SegmentType As MsoSegmentType", |_, this| {
                let (outline, at, role, _) = this.0.point(this.1)?;
                let is_curve = match role {
                    Role::After | Role::Before => true,
                    // The part that ends in the point, or the first one.
                    Role::On | Role::End => {
                        let before = if at.node > 0 || role == Role::End { outline.next(at, true) } else { Some(at) };
                        before.and_then(|at| outline.is_curve(at)).unwrap_or(false)
                    }
                };
                Ok(Value::Long(i32::from(is_curve)))
            })
            .get("EditingType As MsoEditingType", |_, this| {
                let (outline, at, ..) = this.0.point(this.1)?;
                Ok(Value::Long(match outline.node(at).map(PathNode::kind) {
                    Some(NodeKind::Smooth) => 3,
                    Some(NodeKind::Straight) => 2,
                    _ => 1,
                }))
            });
    });
}
