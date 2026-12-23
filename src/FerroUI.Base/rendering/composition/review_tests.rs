//! What a program does to a tree of visuals, in any order: after every frame the picture that is kept from frame to frame
//! is the one painted anew from the visuals, a hit test finds what a walk down the visuals finds, and the lists of the UI
//! thread and of the render thread say the same.
//!
//! A history that fails is cut down to the changes it needs, and those are what the test prints.

use super::*;
use crate::media::immutable::ImmutableSolidColorBrush;
use crate::media::Color;
use crate::rendering::composition::CompositionOptions;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

/// The width and the height of the picture, in cells of one unit.
const SIDE: i32 = 100;

/// A change of a tree. The numbers are taken modulo what there is, so that any part of a history is a history.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    /// The visual `.0` is at `.1`, `.2`, with the size it has.
    Place(u32, i32, i32),
    /// The visual `.0` has the size `.1`, `.2`, where it is.
    Resize(u32, i32, i32),
    /// The visual `.0` clips to its bounds, or no longer.
    Clip(u32),
    /// The visual `.0` fills its bounds with another color.
    Fill(u32),
    /// The visual `.0` draws nothing.
    Empty(u32),
    /// The visual `.0` draws `.1` past its bounds.
    Overdraw(u32, i32),
    /// The visual `.0` is hidden, or shown.
    Hide(u32),
    /// The child `.1` of the visual `.0` is at the place `.2`.
    Move(u32, u32, u32),
    /// `.2` children of the visual `.0`, from `.1` on, are at the place `.3`.
    MoveRange(u32, u32, u32, u32),
    /// The children of the visual `.0` are in the opposite order.
    Reverse(u32),
    /// The child `.1` of the visual `.0` leaves the tree.
    Leave(u32, u32),
    /// Two children of the visual `.0` from `.1` on leave the tree.
    LeaveTwo(u32, u32),
    /// A visual that left comes back below the visual `.0` at the place `.1`.
    Return(u32, u32),
    /// The child `.1` of the visual `.0` is below the visual `.2` at the place `.3`.
    Reparent(u32, u32, u32, u32),
    /// The child `.1` of the visual `.0` is replaced by one that left.
    Replace(u32, u32),
    /// The visual `.0` has the Z index `.1`.
    ZIndex(u32, i32),
    /// The visual `.0` has an opacity of a half, or none: it has a composition visual of its own.
    Opacity(u32),
    /// The visual `.0` is drawn `.1`, `.2` from where it is: it has a composition visual of its own.
    Translate(u32, i32, i32),
    /// The visual `.0` clips with corners, or without.
    Round(u32),
    /// The visual `.0` is drawn again.
    Invalidate(u32),
    /// A hit test before the next frame.
    HitBefore(i32, i32),
    /// The frame is drawn, and what it shows is compared.
    Frame,
}

/// What a history is made of.
#[derive(Clone, Copy, Debug)]
struct Kind {
    visuals: usize,
    /// How many of the first visuals have children.
    parents: usize,
    /// One of so many visuals sets something that needs a composition visual; none with 0.
    layers: usize,
    /// Whether the dirty rectangles of a frame are drawn one at a time.
    apart: bool,
    z_index: bool,
    /// Whether clips have corners. The picture knows none, and no hit test is compared then.
    round: bool,
}

struct Random(u64);

impl Random {
    fn below(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % below.max(1)
    }
    fn number(&mut self) -> u32 {
        self.below(1 << 20) as u32
    }
    fn place(&mut self) -> i32 {
        self.below(110) as i32 - 15
    }
    fn small(&mut self) -> i32 {
        self.below(50) as i32 - 8
    }
    fn size(&mut self) -> i32 {
        4 + self.below(40) as i32
    }
}

fn color_of(number: u32) -> Color {
    // No color that has a name: every number is another one.
    Color::from_uint32(0xFF10_0000 | (number * 7 + 1))
}

/// The tree a history changes, and the picture that is kept from frame to frame.
struct Scene {
    s: CompositorCanvas,
    all: Vec<Ref<TestBorder>>,
    out: Vec<Ref<Visual>>,
    colors: u32,
    numbers: HashMap<String, u32>,
    picture: Vec<u32>,
}

fn rect_of(text: &str) -> Option<[f64; 4]> {
    let mut numbers = text.split(',').map(|part| part.trim().parse::<f64>());
    let rect = [numbers.next()?.ok()?, numbers.next()?.ok()?, numbers.next()?.ok()?, numbers.next()?.ok()?];
    Some([rect[0], rect[1], rect[0] + rect[2], rect[1] + rect[3]])
}

fn meet(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

/// Paints the cells whose middle is in `rect`.
fn fill(picture: &mut [u32], rect: [f64; 4], number: u32) {
    let from = |value: f64| (value - 0.5).ceil().clamp(0.0, f64::from(SIDE)) as i32;
    for y in from(rect[1])..from(rect[3]) {
        for x in from(rect[0])..from(rect[2]) {
            picture[(y * SIDE + x) as usize] = number;
        }
    }
}

const ALL: [f64; 4] = [0.0, 0.0, SIDE as f64, SIDE as f64];

impl Scene {
    fn new(kind: Kind, seed: u64) -> Scene {
        let options = CompositionOptions { use_region_dirty_rect_clipping: Some(kind.apart), ..Default::default() };
        let s = CompositorCanvas::with_options(Size::new(f64::from(SIDE), f64::from(SIDE)), Some(options), |_| {});
        s.render_interface.log().clip_regions_per_draw(kind.apart);
        let mut scene = Scene {
            s,
            all: Vec::new(),
            out: Vec::new(),
            colors: 0,
            numbers: HashMap::new(),
            picture: vec![0; (SIDE * SIDE) as usize],
        };
        let mut random = Random(seed | 1);
        for index in 0..kind.visuals {
            let border = TestBorder::new();
            let is_top = index < 3;
            let (x, y) = if is_top { (random.place(), random.place()) } else { (random.small(), random.small()) };
            let (width, height) = (random.size() + if is_top { 25 } else { 0 }, random.size() + if is_top { 25 } else { 0 });
            border.set_bounds(Rect::new(f64::from(x), f64::from(y), f64::from(width), f64::from(height)));
            if random.below(3) != 0 {
                scene.fill(&border);
            }
            border.set_clip_to_bounds(random.below(3) == 0);
            if kind.layers != 0 && random.below(kind.layers) == 0 {
                border.layer.set(true);
            }
            if is_top {
                scene.s.canvas.add(&border);
            } else {
                let parent = random.below(scene.all.len().min(kind.parents));
                scene.all[parent].add(&border);
            }
            scene.all.push(border);
        }
        scene
    }

    fn fill(&mut self, border: &TestBorder) {
        self.colors += 1;
        let color = color_of(self.colors);
        self.numbers.insert(color.to_string(), self.colors);
        border.set_background(Some(Rc::new(ImmutableSolidColorBrush::new(color))));
    }

    fn at(&self, index: u32) -> Ref<TestBorder> {
        self.all[index as usize % self.all.len()].clone()
    }

    /// The visual `index` of those that have children, the canvas among them.
    fn parent(&self, index: u32, kind: Kind) -> Ref<TestBorder> {
        let count = kind.parents.min(self.all.len()) + 1;
        match index as usize % count {
            0 => self.s.canvas.clone(),
            index => self.all[index - 1].clone(),
        }
    }

    fn told(&self, parent: &TestBorder) {
        if let Some(source) = parent.presentation_source() {
            source.renderer().recalculate_children(parent);
        }
    }

    fn is_below(&self, visual: &Visual, above: &Visual) -> bool {
        let mut at = Some(visual.to_ref());
        while let Some(visual) = at {
            if std::ptr::eq(&*visual, above) {
                return true;
            }
            at = visual.visual_parent();
        }
        false
    }

    fn change(&mut self, change: Change, kind: Kind) -> Result<(), String> {
        match change {
            Change::Place(index, x, y) => {
                let border = self.at(index);
                let bounds = border.bounds();
                border.set_bounds(Rect::new(f64::from(x), f64::from(y), bounds.width, bounds.height));
            }
            Change::Resize(index, width, height) => {
                let border = self.at(index);
                let bounds = border.bounds();
                border.set_bounds(Rect::new(bounds.x, bounds.y, f64::from(width), f64::from(height)));
            }
            Change::Clip(index) => {
                let border = self.at(index);
                border.set_clip_to_bounds(!border.clip_to_bounds());
            }
            Change::Fill(index) => {
                let border = self.at(index);
                self.fill(&border);
            }
            Change::Empty(index) => self.at(index).set_background(None),
            Change::Overdraw(index, over) => {
                let border = self.at(index);
                border.overdraw.set(f64::from(over));
                border.invalidate_visual();
            }
            Change::Hide(index) => {
                let border = self.at(index);
                border.set_is_visible(!border.is_visible());
            }
            Change::Move(parent, from, to) => {
                let parent = self.parent(parent, kind);
                let children = parent.visual_children();
                let count = children.count();
                if count > 1 {
                    children.move_item(from as usize % count, to as usize % count);
                }
            }
            Change::MoveRange(parent, from, length, to) => {
                let parent = self.parent(parent, kind);
                let children = parent.visual_children();
                let count = children.count();
                if count > 2 {
                    let length = 1 + length as usize % (count - 1);
                    let from = from as usize % (count - length + 1);
                    // After `from` the place is that of the last item (`FerroList::move_range`).
                    let to = to as usize % count;
                    if to <= from && to + length <= count || to > from && to + 1 >= length {
                        children.move_range(from, length, to);
                    }
                }
            }
            Change::Reverse(parent) => {
                let parent = self.parent(parent, kind);
                let children = parent.visual_children();
                let order: Vec<usize> = (0..children.count()).rev().collect();
                children.reorder_by_indices(&order);
            }
            Change::Leave(parent, child) => {
                let parent = self.parent(parent, kind);
                let children = parent.visual_children();
                if children.count() != 0 {
                    let child = children.get(child as usize % children.count());
                    children.remove(&child);
                    self.out.push(child);
                    self.told(&parent);
                }
            }
            Change::LeaveTwo(parent, child) => {
                let parent = self.parent(parent, kind);
                let children = parent.visual_children();
                if children.count() > 2 {
                    let from = child as usize % (children.count() - 1);
                    self.out.extend(children.get_range(from, 2));
                    children.remove_range(from, 2);
                    self.told(&parent);
                }
            }
            Change::Return(parent, place) => {
                let parent = self.parent(parent, kind);
                let Some(at) = self.out.iter().position(|child| !self.is_below(&parent, child)) else { return Ok(()) };
                let child = self.out.remove(at);
                let children = parent.visual_children();
                children.insert(place as usize % (children.count() + 1), child);
                self.told(&parent);
            }
            Change::Reparent(from, child, to, place) => {
                let (from, to) = (self.parent(from, kind), self.parent(to, kind));
                let children = from.visual_children();
                if children.count() == 0 {
                    return Ok(());
                }
                let child = children.get(child as usize % children.count());
                if self.is_below(&to, &child) {
                    return Ok(());
                }
                children.remove(&child);
                self.told(&from);
                let children = to.visual_children();
                children.insert(place as usize % (children.count() + 1), child);
                self.told(&to);
            }
            Change::Replace(parent, place) => {
                let parent = self.parent(parent, kind);
                let children = parent.visual_children();
                if children.count() == 0 {
                    return Ok(());
                }
                let Some(at) = self.out.iter().position(|child| !self.is_below(&parent, child)) else { return Ok(()) };
                let child = self.out.remove(at);
                let place = place as usize % children.count();
                self.out.push(children.get(place));
                children.set(place, child);
                self.told(&parent);
            }
            Change::ZIndex(index, value) => self.at(index).set_z_index(value),
            Change::Opacity(index) => {
                let border = self.at(index);
                border.set_opacity(if border.opacity() == 1.0 { 0.5 } else { 1.0 });
            }
            Change::Translate(index, x, y) => {
                let by = Matrix::create_translation(f64::from(x), f64::from(y));
                let transform = (x, y) != (0, 0);
                self.at(index).set_render_transform(
                    transform.then(|| Rc::new(crate::media::immutable::ImmutableTransform::new(by)) as Rc<dyn crate::media::ITransform>),
                );
            }
            Change::Round(index) => {
                let border = self.at(index);
                border.radius.set(if border.radius.get().is_none() { Some(CornerRadius::uniform(3.0)) } else { None });
                border.invalidate_visual();
            }
            Change::Invalidate(index) => self.at(index).invalidate_visual(),
            Change::HitBefore(x, y) => {
                let point = Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
                self.s.renderer.hit_test(point, &self.s.root, None);
                self.s.renderer.hit_test_first(point, &self.s.root, None);
            }
            Change::Frame => return self.frame(kind),
        }
        Ok(())
    }

    /// The children of `visual` as they are painted.
    fn painted(visual: &Visual) -> Vec<Ref<Visual>> {
        let mut children = visual.visual_children().to_vec();
        children.sort_by_key(|child| child.z_index());
        children
    }

    /// Paints `visual`, which is at `x`, `y` of the picture, and what is below it.
    fn paint(&self, visual: &Visual, (x, y): (f64, f64), clip: [f64; 4], picture: &mut Vec<u32>) {
        let Some(border) = visual.downcast_ref::<TestBorder>().filter(|border| border.is_visible()) else { return };
        let (bounds, place) = (border.bounds(), Self::place_of(border));
        let (x, y) = (x + place.0, y + place.1);
        let own = [x, y, x + bounds.width, y + bounds.height];
        let clip = if border.clip_to_bounds() { meet(clip, own) } else { clip };
        if let Some(number) = self.number_of(border) {
            fill(picture, meet(clip, Self::drawn_by(border, own)), number);
        }
        for child in Self::painted(visual) {
            self.paint(&child, (x, y), clip, picture);
        }
    }

    fn drawn_by(border: &TestBorder, own: [f64; 4]) -> [f64; 4] {
        let over = border.overdraw.get();
        [own[0] - over, own[1] - over, own[2] + over, own[3] + over]
    }

    fn number_of(&self, border: &TestBorder) -> Option<u32> {
        let brush = border.background.borrow().clone()?;
        let color = brush.as_solid_color_brush().expect("a color").color().to_string();
        Some(self.numbers[&color])
    }

    /// The visuals below the point, from the topmost.
    fn hit(&self, visual: &Visual, (x, y): (f64, f64), clip: [f64; 4], point: Point, hits: &mut Vec<Ref<Visual>>) {
        let Some(border) = visual.downcast_ref::<TestBorder>().filter(|border| border.is_visible()) else { return };
        let (bounds, place) = (border.bounds(), Self::place_of(border));
        let (x, y) = (x + place.0, y + place.1);
        let own = [x, y, x + bounds.width, y + bounds.height];
        let clip = if border.clip_to_bounds() { meet(clip, own) } else { clip };
        for child in Self::painted(visual).iter().rev() {
            self.hit(child, (x, y), clip, point, hits);
        }
        let area = meet(clip, Self::drawn_by(border, own));
        let is_in = point.x > area[0] && point.x < area[2] && point.y > area[1] && point.y < area[3];
        if is_in && self.number_of(border).is_some() {
            hits.push(visual.to_ref());
        }
    }

    /// Paints what the render thread drew over the picture of the frame before.
    fn show(&mut self) -> Result<Vec<String>, String> {
        let entries = self.s.render_interface.log().take();
        // One context after the other: the one that shows the layer draws nothing of the tree.
        for context in entries.split(|entry| entry == "Dispose").filter(|context| !context.iter().any(|entry| entry == "Blit")) {
            let (mut scale, mut offset) = ((1.0, 1.0), (0.0, 0.0));
            let mut clips = vec![ALL];
            for entry in context {
                let area = |rect: [f64; 4]| {
                    [
                        rect[0] * scale.0 + offset.0,
                        rect[1] * scale.1 + offset.1,
                        rect[2] * scale.0 + offset.0,
                        rect[3] * scale.1 + offset.1,
                    ]
                };
                let clip = clips.last().copied().ok_or("a clip is popped that was not pushed")?;
                if let Some(matrix) = entry.strip_prefix("SetTransform ") {
                    let value = |name: &str| -> f64 {
                        let rest = &matrix[matrix.find(name).expect("a member") + name.len()..];
                        rest[..rest.find([' ', '}']).expect("its end")].parse().expect("a number")
                    };
                    (scale, offset) = ((value("M11:"), value("M22:")), (value("M31:"), value("M32:")));
                } else if let Some(rect) = entry.strip_prefix("PushClip ").or_else(|| entry.strip_prefix("PushRoundedClip ")) {
                    clips.push(meet(clip, area(rect_of(rect).ok_or_else(|| format!("no rectangle: {entry}"))?)));
                } else if entry == "PopClip" {
                    clips.pop();
                } else if entry.starts_with("Clear ") {
                    fill(&mut self.picture, clip, 0);
                } else if let Some(rest) = entry.strip_prefix("DrawRectangle ") {
                    let mut parts = rest.splitn(3, ' ');
                    let (color, rect) = (parts.next().unwrap_or(""), parts.nth(1).unwrap_or(""));
                    let rect = rect_of(rect.split(" shadows").next().unwrap_or("")).ok_or_else(|| format!("no rectangle: {entry}"))?;
                    let number = *self.numbers.get(color).ok_or_else(|| format!("no color of the test: {entry}"))?;
                    fill(&mut self.picture, meet(clip, area(rect)), number);
                } else if entry.starts_with("PushClipRegion") || entry.starts_with("PushGeometryClip") {
                    return Err(format!("the test does not know {entry}"));
                }
            }
            if clips.len() != 1 {
                return Err(format!("{} clips are left", clips.len() - 1));
            }
        }
        Ok(entries)
    }

    fn name(&self, visual: &Visual) -> String {
        if std::ptr::eq(visual, &*self.s.root as &Visual) {
            return "root".into();
        }
        if std::ptr::eq(visual, &*self.s.canvas as &Visual) {
            return "canvas".into();
        }
        match self.all.iter().position(|border| std::ptr::eq(&**border as &Visual, visual)) {
            Some(index) => format!("{index}"),
            None => "?".into(),
        }
    }

    fn names(&self, visuals: &[Ref<Visual>]) -> String {
        visuals.iter().map(|visual| self.name(visual)).collect::<Vec<_>>().join(" ")
    }

    /// The visuals below `visual`, one on each line.
    fn tree(&self, visual: &Visual, depth: usize, text: &mut String) {
        if let Some(border) = visual.downcast_ref::<TestBorder>() {
            let own = if visual.has_composition_visual() { " own" } else { "" };
            let item = visual.composition_item().map_or(String::new(), |item| format!(" item {} below {}", item.index() as i32, item.below()));
            let _ = writeln!(
                text,
                "    {:depth$}{} at {} fill {:?}{}{}{}{own}{item}",
                "",
                self.name(visual),
                border.bounds(),
                self.number_of(border),
                if border.clip_to_bounds() { " clips" } else { "" },
                if border.is_visible() { "" } else { " hidden" },
                if border.z_index() != 0 { format!(" z {}", border.z_index()) } else { String::new() },
            );
        }
        for child in visual.visual_children().to_vec() {
            self.tree(&child, depth + 2, text);
        }
    }

    /// Where a visual draws, in the visual above it.
    fn place_of(border: &TestBorder) -> (f64, f64) {
        let by = border.render_transform().map_or(Matrix::IDENTITY, |transform| transform.value());
        (border.bounds().x + by.m31, border.bounds().y + by.m32)
    }

    fn frame(&mut self, kind: Kind) -> Result<(), String> {
        self.s.run_jobs();
        let entries = self.show()?;
        let mut painted = vec![0; self.picture.len()];
        self.paint(&self.s.root, (0.0, 0.0), ALL, &mut painted);
        if let Some(at) = (0..painted.len()).find(|&at| painted[at] != self.picture[at]) {
            let count = (0..painted.len()).filter(|&at| painted[at] != self.picture[at]).count();
            let mut tree = String::new();
            self.tree(&self.s.root, 0, &mut tree);
            return Err(format!(
                "picture: {count} cells, the first at {}, {}: shows {}, should show {}\n{tree}    drawn: {entries:?}",
                at as i32 % SIDE,
                at as i32 / SIDE,
                self.picture[at],
                painted[at]
            ));
        }
        for number in 0..if kind.round { 0 } else { 12 } {
            let point = Point::new(f64::from(number * 37 % SIDE) + 0.5, f64::from(number * 61 % SIDE) + 0.5);
            let mut hits = Vec::new();
            self.hit(&self.s.root, (0.0, 0.0), [f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY], point, &mut hits);
            let found = self.s.renderer.hit_test(point, &self.s.root, None);
            let first = self.s.renderer.hit_test_first(point, &self.s.root, None);
            if found != hits || first != hits.first().cloned() {
                let mut tree = String::new();
                self.tree(&self.s.root, 0, &mut tree);
                return Err(format!(
                    "hit test at {point}: finds [{}], the first {:?}, should find [{}]\n{tree}",
                    self.names(&found),
                    first.map(|first| self.name(&first)),
                    self.names(&hits)
                ));
            }
        }
        Ok(())
    }
}

/// What a history shows that is not right.
fn run(kind: Kind, seed: u64, changes: &[Change]) -> Result<(), String> {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut scene = Scene::new(kind, seed);
        scene.frame(kind).map_err(|error| format!("the first frame: {error}"))?;
        for change in changes {
            scene.change(*change, kind)?;
        }
        scene.frame(kind)
    }));
    result.unwrap_or_else(|panic| {
        let text = panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|text| text.to_string()));
        Err(format!("panic: {}", text.unwrap_or_default()))
    })
}

fn history(kind: Kind, random: &mut Random, frames: usize) -> Vec<Change> {
    let mut changes = Vec::new();
    for _ in 0..frames {
        for _ in 0..1 + random.below(4) {
            let (a, b, c, d) = (random.number(), random.number(), random.number(), random.number());
            changes.push(match random.below(28) {
                0..=2 => Change::Place(a, random.small(), random.small()),
                3 => Change::Place(a % 3, random.place(), random.place()),
                4 => Change::Resize(a, random.size(), random.size()),
                5 | 6 => Change::Clip(a),
                7 => Change::Fill(a),
                8 => Change::Empty(a),
                9 => Change::Overdraw(a, random.below(8) as i32),
                10 | 11 => Change::Hide(a),
                12 | 13 => Change::Move(a, b, c),
                14 => Change::MoveRange(a, b, c, d),
                15 => Change::Reverse(a),
                16 | 17 => Change::Leave(a, b),
                18 => Change::LeaveTwo(a, b),
                19 | 20 => Change::Return(a, b),
                21 => Change::Reparent(a, b, c, d),
                22 => Change::Replace(a, b),
                23 if kind.z_index => Change::ZIndex(a, random.below(3) as i32 - 1),
                24 if kind.layers != 0 => Change::Opacity(a),
                26 if kind.layers != 0 => Change::Translate(a, random.below(9) as i32 - 4, random.below(3) as i32 * 7),
                27 if kind.round => Change::Round(a),
                25 => Change::HitBefore(random.below(100) as i32, random.below(100) as i32),
                _ => Change::Invalidate(a),
            });
        }
        changes.push(Change::Frame);
    }
    changes
}

/// The changes of `changes` that are needed for a fault that starts as `error` does.
fn cut_down(kind: Kind, seed: u64, mut changes: Vec<Change>, error: &str, until: Instant) -> (Vec<Change>, String) {
    let sort = |error: &str| error.split([':', ' ']).next().unwrap_or("").to_string();
    let (sought, mut said) = (sort(error), error.to_string());
    let mut length = changes.len() / 2;
    while length != 0 {
        let mut at = 0;
        while at < changes.len() && Instant::now() < until {
            let mut less = changes.clone();
            less.drain(at..(at + length).min(changes.len()));
            match run(kind, seed, &less) {
                Err(error) if sort(&error) == sought => (changes, said) = (less, error),
                _ => at += length,
            }
        }
        length /= 2;
    }
    (changes, said)
}

/// Runs `histories` histories of `frames` frames, and says one of each sort of fault: those that need the same sorts of changes.
fn assert_histories(kind: Kind, histories: u64, frames: usize) {
    let mut faults: Vec<(String, u32, String)> = Vec::new();
    let mut failed = 0;
    let until = Instant::now() + Duration::from_secs(75);
    for number in 1..=histories {
        let seed = number.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let changes = history(kind, &mut Random(seed ^ 0x55), frames);
        if let Err(error) = run(kind, seed, &changes) {
            failed += 1;
            if Instant::now() < until {
                let limit = until.min(Instant::now() + Duration::from_secs(20));
                let (changes, error) = cut_down(kind, seed, changes, &error, limit);
                let mut sorts: Vec<String> =
                    changes.iter().map(|change| format!("{change:?}").split('(').next().unwrap_or("").to_string()).collect();
                sorts.sort();
                sorts.dedup();
                let sort = sorts.join(" ");
                match faults.iter_mut().find(|(known, ..)| *known == sort) {
                    Some((_, count, _)) => *count += 1,
                    None => faults.push((sort, 1, format!("history {number}: {changes:?}\n  {error}"))),
                }
            }
        }
    }
    let mut text = String::new();
    for (sort, count, fault) in &faults {
        let _ = writeln!(text, "SORT {sort}: {count} histories, one of them\n  {fault}");
    }
    assert!(failed == 0, "FAULTS {kind:?}: {failed} of {histories} histories\n{text}");
}

/// Drawings alone, few enough to be items of one composition visual.
#[test]
fn drawings_in_any_history_are_shown_and_hit_as_the_visuals_are() {
    assert_histories(Kind { visuals: 14, parents: 6, layers: 0, apart: false, z_index: false, round: false }, 150, 40);
}

/// More drawings than a block of the hit tests and a range of the render thread have, with Z indexes.
#[test]
fn many_drawings_in_any_history_are_shown_and_hit_as_the_visuals_are() {
    assert_histories(Kind { visuals: 170, parents: 12, layers: 0, apart: true, z_index: true, round: false }, 25, 40);
}

/// So many children that a visual with them has a composition visual for their number, and more in a clip than its item cuts.
#[test]
fn many_children_in_any_history_are_shown_and_hit_as_the_visuals_are() {
    assert_histories(Kind { visuals: 130, parents: 2, layers: 0, apart: false, z_index: false, round: false }, 25, 40);
}

/// Composition visuals between the drawings.
#[test]
fn composition_visuals_between_drawings_are_shown_and_hit_as_the_visuals_are() {
    assert_histories(Kind { visuals: 24, parents: 9, layers: 9, apart: true, z_index: true, round: false }, 100, 40);
}

/// Clips with corners, inside one another.
#[test]
fn clips_with_corners_in_any_history_cut_what_the_visuals_do() {
    assert_histories(Kind { visuals: 18, parents: 9, layers: 0, apart: false, z_index: false, round: true }, 80, 40);
}

/// Children that move together are painted and hit in the order the list has them, wherever they go.
#[test]
fn a_range_of_children_that_moves_is_shown_in_the_order_of_the_children() {
    for count in [4usize, 6, 40] {
        for length in 1..count.min(5) {
            for from in 0..=count - length {
                for to in 0..count {
                    let fits = to <= from && to + length <= count || to > from && to + 1 >= length;
                    if !fits || (count > 6 && (from % 7 != 0 || to % 5 != 0)) {
                        continue;
                    }
                    let s = CompositorCanvas::new();
                    let tiles: Vec<_> = (0..count).map(|_| TestBorder::filled(10.0, 10.0, 20.0, 20.0)).collect();
                    for tile in &tiles {
                        s.canvas.add(tile);
                    }
                    s.run_jobs();
                    let children = s.canvas.visual_children();
                    children.move_range(from, length, to);
                    s.run_jobs();
                    let order = children.to_vec();
                    let step = format!("{length} of {count} from {from} to {to}");
                    assert_eq!(order, item_elements(&s.root), "{step}: the list");
                    let hits: Vec<_> = order.iter().rev().cloned().collect();
                    assert_eq!(hits, s.renderer.hit_test(Point::new(15.0, 15.0), &s.root, None), "{step}: the hit test");
                }
            }
        }
    }
}

/// A visual that is not shown is not hit, whether a filter is given or not, in a short list and in a long one.
#[test]
fn a_hidden_visual_is_not_hit() {
    for count in [1usize, 40] {
        let s = CompositorCanvas::new();
        let tiles: Vec<_> = (0..count).map(|_| TestBorder::filled(10.0, 10.0, 20.0, 20.0)).collect();
        for tile in &tiles {
            s.canvas.add(tile);
        }
        s.assert_hit_test_first(15.0, 15.0, None, tiles.last());
        tiles[count - 1].set_is_visible(false);
        s.assert_hit_test_first(15.0, 15.0, None, if count == 1 { None } else { Some(&tiles[count - 2]) });
    }
}

/// A visual that clips no more leaves what was in its clip where it is, also for the hit tests of a long list.
#[test]
fn what_a_clip_no_longer_cuts_is_hit_where_it_is() {
    for take_out in [false, true] {
        let s = CompositorCanvas::new();
        let clip = clipping(Rect::new(100.0, 100.0, 50.0, 50.0), &[]);
        s.canvas.add(&clip);
        let inside: Vec<_> = (0..30).map(|_| TestBorder::filled(5.0, 5.0, 20.0, 20.0)).collect();
        for tile in &inside {
            clip.add(tile);
        }
        for _ in 0..70 {
            s.canvas.add(&TestBorder::filled(400.0, 400.0, 20.0, 20.0));
        }
        s.assert_hit_test_first(110.0, 110.0, None, inside.last());
        let last = &inside[29];
        if take_out {
            // Out of the clip, with the offset it had in it.
            clip.remove(last);
            s.canvas.visual_children().insert(1, last.clone().upcast());
            s.renderer.recalculate_children(&s.canvas);
            s.assert_hit_test_first(10.0, 10.0, None, Some(last));
            s.assert_hit_test_first(110.0, 110.0, None, Some(&inside[28]));
        } else {
            clip.set_clip_to_bounds(false);
            clip.set_bounds(Rect::new(200.0, 200.0, 5.0, 5.0));
            s.assert_hit_test_first(210.0, 210.0, None, Some(last));
            s.assert_hit_test_first(110.0, 110.0, None, None);
        }
    }
}

/// A visual below a clip that gets a composition visual while the clip moves in the same pass is where it is.
#[test]
fn a_composition_visual_that_comes_below_a_clip_that_moves_is_where_the_visuals_are() {
    for before in [false, true] {
        let s = CompositorCanvas::new();
        let leaf = TestBorder::filled(2.0, 2.0, 20.0, 20.0);
        let between = TestBorder::new();
        between.set_bounds(Rect::new(3.0, 3.0, 40.0, 40.0));
        between.add(&leaf);
        let clip = clipping(Rect::new(100.0, 100.0, 60.0, 60.0), &[&between]);
        s.canvas.add(&clip);
        s.assert_hit_test_first(110.0, 110.0, None, Some(&leaf));
        if before {
            leaf.set_opacity(0.5);
            clip.set_bounds(Rect::new(300.0, 100.0, 60.0, 60.0));
        } else {
            clip.set_bounds(Rect::new(300.0, 100.0, 60.0, 60.0));
            leaf.composition_visual();
        }
        s.assert_hit_test_first(310.0, 110.0, None, Some(&leaf));
        s.assert_hit_test_first(110.0, 110.0, None, None);
        clip.set_bounds(Rect::new(500.0, 100.0, 60.0, 60.0));
        s.assert_hit_test_first(510.0, 110.0, None, Some(&leaf));
        s.assert_hit_test_first(310.0, 110.0, None, None);
    }
}

/// A filter may change the tree and have frames drawn: the hit test goes on in the list there is then.
#[test]
fn a_filter_that_changes_the_tree_does_not_stop_a_hit_test() {
    for count in [20usize, 45, 3000] {
        let s = CompositorCanvas::new();
        // Shown by one composition visual, however many they are.
        let tiles: Vec<_> = (0..count).map(|_| TestBorder::filled(10.0, 10.0, 20.0, 20.0)).collect();
        for tile in &tiles {
            s.canvas.visual_children().add(tile.clone().upcast());
        }
        s.renderer.recalculate_children(&s.canvas);
        s.run_jobs();
        let calls = Cell::new(0);
        let filter = |visual: &Visual| {
            if std::ptr::eq(visual, &*s.root as &Visual) || std::ptr::eq(visual, &*s.canvas as &Visual) {
                return true;
            }
            calls.set(calls.get() + 1);
            if calls.get() == 2 {
                s.canvas.visual_children().remove_range(3, count - 3);
                s.renderer.recalculate_children(&s.canvas);
                s.run_jobs();
            }
            false
        };
        assert!(s.renderer.hit_test(Point::new(15.0, 15.0), &s.root, Some(&filter)).is_empty());
        assert_eq!(calls.get(), 2 + 3, "{count}");
        s.assert_hit_test_first(15.0, 15.0, None, Some(&tiles[2]));
    }
}

/// Bytes that are appended to a finished recording come after the ones it has, however they are appended.
#[test]
fn bytes_are_appended_to_a_finished_recording() {
    use crate::rendering::composition::drawing::RenderDataWriter;

    for length in [1usize, 15, 16, 17, 64] {
        let mut writer = RenderDataWriter::new();
        (0..length).for_each(|byte| writer.write(byte as u8));
        writer.seal_into_arena();
        writer.reserve(5).copy_from_slice(&[201, 202, 203, 204, 205]);
        let expected: Vec<u8> = (0..length as u8).chain(201..=205).collect();
        assert_eq!(expected, writer.written(), "{length}");
    }
}

/// A visual that goes from one composition visual to another and back with the drawing it has leaves nothing behind on the render thread: what an item
/// took is there for the next one, so that a few places are enough for all of them.
#[test]
fn a_visual_that_goes_back_and_forth_keeps_no_memory_of_the_items_it_was() {
    let s = CompositorCanvas::new();
    let tile = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
    let layers = [TestBorder::layer(0.0, 0.0, 100.0, 100.0), TestBorder::layer(100.0, 0.0, 100.0, 100.0)];
    layers.iter().for_each(|layer| s.canvas.add(layer));
    layers[0].add(&tile);
    s.run_jobs();
    let mut places = std::collections::HashSet::new();
    let mut data = std::collections::HashSet::new();
    for turn in 0..200 {
        layers[turn % 2].remove(&tile);
        layers[1 - turn % 2].add(&tile);
        s.run_jobs();
        let items = server_items(&s, &layers[1 - turn % 2]);
        assert_eq!(1, items.len());
        places.insert(Rc::as_ptr(&items[0]) as usize);
        data.insert(Rc::as_ptr(&items[0].data().expect("a drawing")) as usize);
    }
    assert!(places.len() < 100, "200 items took {} places, and their drawing {}", places.len(), data.len());
}
